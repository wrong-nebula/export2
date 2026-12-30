//! Pure-Rust Automotive, Robotics & `IoT` Telemetry engine (`#![forbid(unsafe_code)]`).
//!
//! Supports 9 automotive, robotics, drone, and `IoT` telemetry formats (`MediaKind::Telemetry`) with zero new dependencies:
//! - **CAN Database** (`.dbc`): Vector CAN bus messages (`BO_`), signals (`SG_`), scaling/units, and ECU nodes (`BU_:`)
//! - **Vector CAN ASCII Trace** (`.canasc` / `.can.asc`): Timestamped CAN frames, channels, DLC, hex payloads, and `ErrorFrame` auditing
//! - **Linux `SocketCAN` Log** (`.candump`): `candump -L` timestamped interface/ID/hex frame streams
//! - **Foxglove / ROS 2 MCAP** (`.mcap`): Binary `\x89MCAP0\r\n` container (`Header`, `Schema`, `Channel`, `Message`, `Footer`)
//! - **ROS URDF Robot** (`.urdf`): Unified Robot Description XML links, inertial masses, joints, origins, and safety `<limit>` bounds
//! - **Gazebo SDF World** (`.world` / `.sdf.xml`): Simulation Description Format models, links, joints, sensors, and gravity
//! - **NMEA-0183 GNSS/IMU** (`.nmea`): `$GPGGA`/`$GPRMC`/`$GPVTG`/`$HCHDG` sentences with real XOR `*XX` checksum verification
//! - **`InfluxDB` Line Protocol** (`.lp`): `IoT` measurements, tag sets, typed numeric fields, and nanosecond timestamps
//! - **`MAVLink` Mission Waypoints** (`.waypoints`): `QGC WPL 110` flight plans with lat/lon/alt, command IDs, and speed/altitude safety clamping

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use quick_xml::Reader;
use quick_xml::events::Event;
use serde_json::json;

use crate::bundle::BundleEntry;
use crate::diff::TelemetryDiff;
use crate::error::{Error, Result};
use crate::format::{Format, MediaKind};
use crate::inspect::{AssetInspection, TelemetryInfo, TelemetryItemPreview};
use crate::recipe::Operation;

const MAX_TELEM_ITEMS: usize = 16_384;
const MCAP_MAGIC: &[u8; 8] = b"\x89MCAP0\r\n";

#[derive(Debug, Clone)]
pub(crate) struct CanSignal {
    pub(crate) name: String,
    pub(crate) msg_id: u32,
    pub(crate) start_bit: u16,
    pub(crate) length: u16,
    pub(crate) byte_order: u8, // 0 = Motorola (BE), 1 = Intel (LE)
    pub(crate) is_signed: bool,
    pub(crate) scale: f64,
    pub(crate) offset: f64,
    pub(crate) min: f64,
    pub(crate) max: f64,
    pub(crate) unit: String,
    pub(crate) receivers: String,
}

impl Default for CanSignal {
    fn default() -> Self {
        Self {
            name: String::new(),
            msg_id: 0,
            start_bit: 0,
            length: 8,
            byte_order: 1,
            is_signed: false,
            scale: 1.0,
            offset: 0.0,
            min: 0.0,
            max: 0.0,
            unit: String::new(),
            receivers: "Vector__XXX".to_owned(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct TelemetryFrame {
    pub(crate) timestamp_sec: f64,
    pub(crate) channel: String,
    pub(crate) id: String,
    pub(crate) payload_hex: String,
    pub(crate) fields: BTreeMap<String, f64>,
    pub(crate) tags: BTreeMap<String, String>,
    pub(crate) unit: String,
    pub(crate) is_error: bool,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct RobotLink {
    pub(crate) name: String,
    pub(crate) mass_kg: Option<f64>,
    pub(crate) visual_geom: String,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct RobotJoint {
    pub(crate) name: String,
    pub(crate) joint_type: String,
    pub(crate) parent: String,
    pub(crate) child: String,
    pub(crate) origin_xyz: [f64; 3],
    pub(crate) lower: Option<f64>,
    pub(crate) upper: Option<f64>,
    pub(crate) effort: Option<f64>,
    pub(crate) velocity: Option<f64>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct GpsPoint {
    pub(crate) seq: u32,
    pub(crate) timestamp_sec: f64,
    pub(crate) lat: f64,
    pub(crate) lon: f64,
    pub(crate) alt_m: f64,
    pub(crate) speed_mps: f64,
    pub(crate) command: u16,
    pub(crate) frame_type: u8,
    pub(crate) sentence_type: String,
    pub(crate) checksum_ok: bool,
    pub(crate) precision_decimals: u8,
}

#[derive(Debug, Clone)]
pub(crate) struct TelemetryDoc {
    pub(crate) telemetry_kind: String,
    pub(crate) name: String,
    pub(crate) nodes: Vec<String>,
    pub(crate) signals: Vec<CanSignal>,
    pub(crate) channels: BTreeMap<u16, (String, String)>, // channel_id -> (topic, encoding)
    pub(crate) frames: Vec<TelemetryFrame>,
    pub(crate) links: Vec<RobotLink>,
    pub(crate) joints: Vec<RobotJoint>,
    pub(crate) gps_points: Vec<GpsPoint>,
    pub(crate) comments: Vec<String>,
    pub(crate) metadata: BTreeMap<String, String>,
}

impl TelemetryDoc {
    fn new(kind: &str) -> Self {
        Self {
            telemetry_kind: kind.to_owned(),
            name: String::new(),
            nodes: Vec::new(),
            signals: Vec::new(),
            channels: BTreeMap::new(),
            frames: Vec::new(),
            links: Vec::new(),
            joints: Vec::new(),
            gps_points: Vec::new(),
            comments: Vec::new(),
            metadata: BTreeMap::new(),
        }
    }
}

fn kind_for_format(format: Format) -> &'static str {
    match format {
        Format::Dbc => "CAN Database (DBC)",
        Format::CanAsc => "Vector CAN Trace (ASC)",
        Format::Candump => "SocketCAN Log",
        Format::Mcap => "ROS 2 MCAP Recording",
        Format::Urdf => "ROS URDF Robot",
        Format::GazeboSdf => "Gazebo SDF World",
        Format::Nmea => "NMEA-0183 GNSS/IMU",
        Format::InfluxLp => "InfluxDB Line Protocol",
        Format::Waypoints => "MAVLink Waypoints",
        _ => "Telemetry Asset",
    }
}

pub(crate) fn inspect(format: Format, bytes: &[u8]) -> Result<AssetInspection> {
    let doc = parse_telemetry(format, bytes)?;
    let info = build_telemetry_info(&doc);
    let mut inspection = AssetInspection::new(format, bytes.len());
    inspection.kind = MediaKind::Telemetry;
    inspection.width = Some(960);
    inspection.height = Some(560);
    inspection.telemetry = Some(info);
    inspection.export_targets = format.export_targets().to_vec();
    Ok(inspection)
}

pub(crate) fn process(
    format: Format,
    bytes: &[u8],
    ops: &[Operation],
    target: Format,
) -> Result<(Vec<u8>, Vec<String>)> {
    let mut doc = parse_telemetry(format, bytes)?;
    let mut applied = Vec::new();

    for op in ops {
        match op {
            Operation::TelemFilterIds {
                can_ids,
                topics,
                query,
            } => {
                let kept = apply_filter_ids(&mut doc, can_ids, topics, query.as_deref());
                applied.push(format!("telem-filter-ids ({kept} items kept)"));
            }
            Operation::TelemResample { target_hz } => {
                let kept = apply_resample(&mut doc, *target_hz);
                applied.push(format!(
                    "telem-resample ({kept} samples @ {:.1} Hz)",
                    target_hz.clamp(0.1, 1000.0)
                ));
            }
            Operation::TelemRebaseTime { start_sec } => {
                let shifted = apply_rebase_time(&mut doc, *start_sec);
                applied.push(format!("telem-rebase-time ({shifted} samples -> {start_sec:.2}s)"));
            }
            Operation::TelemAnonymizeGps {
                precision_decimals,
                shift_lat,
                shift_lon,
            } => {
                let count = apply_anonymize_gps(&mut doc, *precision_decimals, *shift_lat, *shift_lon);
                applied.push(format!(
                    "telem-anonymize-gps ({count} points masked to {precision_decimals} dp)"
                ));
            }
            Operation::TelemClampLimits {
                max_altitude_m,
                max_speed_mps,
                max_effort,
            } => {
                let clamped = apply_clamp_limits(&mut doc, *max_altitude_m, *max_speed_mps, *max_effort);
                applied.push(format!("telem-clamp-limits ({clamped} values clamped)"));
            }
            Operation::TelemStripErrors => {
                let removed = apply_strip_errors(&mut doc);
                applied.push(format!("telem-strip-errors ({removed} error/corrupt entries removed)"));
            }
            Operation::TelemNormalizeUnits => {
                let norm = apply_normalize_units(&mut doc);
                applied.push(format!("telem-normalize-units ({norm} records normalized to SI)"));
            }
            Operation::TelemAuditRobot => {
                let fixed = apply_audit_robot(&mut doc);
                applied.push(format!("telem-audit-robot ({fixed} robot link/joint issues repaired)"));
            }
            Operation::TelemStripMetadata => {
                let stripped = apply_strip_metadata(&mut doc);
                applied.push(format!("telem-strip-metadata ({stripped} comments/meta stripped)"));
            }
            Operation::TelemSort { by, descending } => {
                apply_sort(&mut doc, by, *descending);
                applied.push(format!(
                    "telem-sort ({by}, {})",
                    if *descending { "desc" } else { "asc" }
                ));
            }
            _ => {}
        }
    }

    let out = encode_telemetry(&doc, target)?;
    Ok((out, applied))
}

/// Merges multiple telemetry, CAN, ROS, or GNSS assets into a single target format.
pub fn merge_telemetry(inputs: &[(&str, &[u8])], target: Format) -> Result<Vec<u8>> {
    if inputs.is_empty() {
        return Err(Error::codec("telemetry", "merge_telemetry requires at least one input"));
    }
    let mut merged = TelemetryDoc::new(kind_for_format(target));

    for (name, bytes) in inputs {
        let fmt = Format::detect(Some(std::path::Path::new(name)), bytes)?;
        let doc = parse_telemetry(fmt, bytes)?;
        if merged.name.is_empty() && !doc.name.is_empty() {
            merged.name = doc.name;
        }
        for n in doc.nodes {
            if !merged.nodes.contains(&n) && merged.nodes.len() < MAX_TELEM_ITEMS {
                merged.nodes.push(n);
            }
        }
        for s in doc.signals {
            if merged.signals.len() < MAX_TELEM_ITEMS {
                merged.signals.push(s);
            }
        }
        for (cid, pair) in doc.channels {
            if merged.channels.values().any(|existing| existing == &pair) {
                continue;
            }
            let next_id = if merged.channels.contains_key(&cid) {
                merged.channels.keys().copied().max().unwrap_or(0).saturating_add(1)
            } else {
                cid
            };
            merged.channels.insert(next_id, pair);
        }
        for f in doc.frames {
            if merged.frames.len() < MAX_TELEM_ITEMS {
                merged.frames.push(f);
            }
        }
        for l in doc.links {
            if merged.links.len() < MAX_TELEM_ITEMS {
                merged.links.push(l);
            }
        }
        for j in doc.joints {
            if merged.joints.len() < MAX_TELEM_ITEMS {
                merged.joints.push(j);
            }
        }
        for mut pt in doc.gps_points {
            if merged.gps_points.len() < MAX_TELEM_ITEMS {
                pt.seq = merged.gps_points.len() as u32;
                merged.gps_points.push(pt);
            }
        }
        for c in doc.comments {
            if merged.comments.len() < MAX_TELEM_ITEMS {
                merged.comments.push(c);
            }
        }
        for (k, v) in doc.metadata {
            merged.metadata.entry(k).or_insert(v);
        }
    }

    // Deduplicate signals, links, joints by name
    let mut seen_sig = BTreeSet::new();
    merged
        .signals
        .retain(|s| seen_sig.insert(format!("{}:{}", s.msg_id, s.name.to_ascii_lowercase())));
    let mut seen_link = BTreeSet::new();
    merged
        .links
        .retain(|l| seen_link.insert(l.name.to_ascii_lowercase()));
    let mut seen_joint = BTreeSet::new();
    merged
        .joints
        .retain(|j| seen_joint.insert(j.name.to_ascii_lowercase()));

    encode_telemetry(&merged, target)
}

/// Computes a structural telemetry/robotics diff between two assets.
pub(crate) fn diff_telemetry(
    before_fmt: Format,
    before_bytes: &[u8],
    after_fmt: Format,
    after_bytes: &[u8],
) -> Option<TelemetryDiff> {
    let doc_a = parse_telemetry(before_fmt, before_bytes).ok()?;
    let doc_b = parse_telemetry(after_fmt, after_bytes).ok()?;
    let info_a = build_telemetry_info(&doc_a);
    let info_b = build_telemetry_info(&doc_b);

    let keys_of = |doc: &TelemetryDoc| -> BTreeSet<String> {
        let mut set = BTreeSet::new();
        for (topic, _) in doc.channels.values() {
            set.insert(topic.clone());
        }
        for s in &doc.signals {
            set.insert(s.name.clone());
        }
        for f in &doc.frames {
            if !f.id.is_empty() {
                set.insert(f.id.clone());
            } else if !f.channel.is_empty() {
                set.insert(f.channel.clone());
            }
        }
        for l in &doc.links {
            set.insert(l.name.clone());
        }
        for j in &doc.joints {
            set.insert(j.name.clone());
        }
        set.remove("");
        set
    };

    let set_a = keys_of(&doc_a);
    let set_b = keys_of(&doc_b);

    Some(TelemetryDiff {
        messages_delta: (info_b.message_count as i64) - (info_a.message_count as i64),
        signals_delta: (info_b.signal_count as i64) - (info_a.signal_count as i64),
        links_delta: (info_b.link_count as i64) - (info_a.link_count as i64),
        errors_delta: (info_b.error_count as i64) - (info_a.error_count as i64),
        duration_delta_sec: round3(info_b.duration_sec - info_a.duration_sec),
        added_channels: set_b.difference(&set_a).take(16).cloned().collect(),
        removed_channels: set_a.difference(&set_b).take(16).cloned().collect(),
    })
}

/// Explodes a telemetry asset into per-channel/per-ID CSV streams, robot link summary, `#telem-chart` SVG, and `telemetry-audit.json`.
pub(crate) fn explode_telemetry(format: Format, bytes: &[u8], stem: &str) -> Result<Vec<BundleEntry>> {
    let doc = parse_telemetry(format, bytes)?;
    let info = build_telemetry_info(&doc);
    let mut entries = Vec::new();

    if !doc.frames.is_empty() {
        let mut by_key: BTreeMap<String, Vec<&TelemetryFrame>> = BTreeMap::new();
        for f in &doc.frames {
            let key = if !f.id.is_empty() {
                f.id.clone()
            } else if !f.channel.is_empty() {
                f.channel.clone()
            } else {
                "stream".to_owned()
            };
            by_key.entry(key).or_default().push(f);
        }
        for (idx, (key, list)) in by_key.into_iter().take(16).enumerate() {
            let mut csv = String::from("timestamp_sec,channel,id,payload_hex,is_error,fields\n");
            for f in list {
                let fld = f
                    .fields
                    .iter()
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect::<Vec<_>>()
                    .join(";");
                let _ = writeln!(
                    csv,
                    "{:.6},{},{},{},{},{}",
                    f.timestamp_sec,
                    csv_cell(&f.channel),
                    csv_cell(&f.id),
                    csv_cell(&f.payload_hex),
                    f.is_error,
                    csv_cell(&fld)
                );
            }
            entries.push(BundleEntry {
                path: format!("{stem}_ch{:02}_{}.csv", idx + 1, sanitize_slug(&key)),
                bytes: csv.into_bytes(),
                input_bytes: bytes.len(),
                format: "csv".to_owned(),
            });
        }
    } else if !doc.gps_points.is_empty() {
        entries.push(BundleEntry {
            path: format!("{stem}_track.csv"),
            bytes: encode_csv_report(&doc).into_bytes(),
            input_bytes: bytes.len(),
            format: "csv".to_owned(),
        });
    } else {
        entries.push(BundleEntry {
            path: format!("{stem}_telemetry.csv"),
            bytes: encode_csv_report(&doc).into_bytes(),
            input_bytes: bytes.len(),
            format: "csv".to_owned(),
        });
    }

    entries.push(BundleEntry {
        path: format!("{stem}_chart.svg"),
        bytes: render_telemetry_svg(&doc, &info).into_bytes(),
        input_bytes: bytes.len(),
        format: "svg".to_owned(),
    });
    entries.push(BundleEntry {
        path: "telemetry-audit.json".to_owned(),
        bytes: encode_json_report(&doc, &info).into_bytes(),
        input_bytes: bytes.len(),
        format: "jsondata".to_owned(),
    });
    Ok(entries)
}

// ---------------------------------------------------------------------------
// Parsers Across All 9 Automotive / Robotics / IoT Telemetry Formats
// ---------------------------------------------------------------------------

fn parse_telemetry(format: Format, bytes: &[u8]) -> Result<TelemetryDoc> {
    match format {
        Format::Dbc => parse_dbc(&String::from_utf8_lossy(bytes)),
        Format::CanAsc => parse_canasc(&String::from_utf8_lossy(bytes)),
        Format::Candump => parse_candump(&String::from_utf8_lossy(bytes)),
        Format::Mcap => parse_mcap(bytes),
        Format::Urdf => parse_urdf(&String::from_utf8_lossy(bytes)),
        Format::GazeboSdf => parse_gazebo_sdf(&String::from_utf8_lossy(bytes)),
        Format::Nmea => parse_nmea(&String::from_utf8_lossy(bytes)),
        Format::InfluxLp => parse_influx_lp(&String::from_utf8_lossy(bytes)),
        Format::Waypoints => parse_waypoints(&String::from_utf8_lossy(bytes)),
        _ => Err(Error::codec(
            format.extension(),
            format!("unsupported telemetry source format {format}"),
        )),
    }
}

#[expect(clippy::too_many_lines, reason = "parses Vector DBC ECUs, BO_ messages, SG_ signals with scaling/min/max/units, and CM_ comments")]
fn parse_dbc(text: &str) -> Result<TelemetryDoc> {
    let mut doc = TelemetryDoc::new("CAN Database (DBC)");
    let mut cur_msg_id: Option<u32> = None;
    let mut saw_dbc = false;

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("VERSION") {
            saw_dbc = true;
            let ver = rest.trim().trim_matches('"');
            if !ver.is_empty() {
                doc.metadata.insert("dbc.version".to_owned(), ver.to_owned());
            }
        } else if let Some(rest) = line.strip_prefix("BU_:") {
            saw_dbc = true;
            for node in rest.split_whitespace() {
                if doc.nodes.len() < MAX_TELEM_ITEMS && !doc.nodes.contains(&node.to_owned()) {
                    doc.nodes.push(node.to_owned());
                }
            }
        } else if let Some(rest) = line.strip_prefix("BO_ ") {
            saw_dbc = true;
            let mut parts = rest.split_whitespace();
            let id = parts.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
            let msg_name = parts
                .next()
                .map_or_else(|| format!("MSG_{id:X}"), |s| s.trim_end_matches(':').to_owned());
            let dlc = parts.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(8);
            let tx = parts.next().unwrap_or("Vector__XXX").to_owned();
            cur_msg_id = Some(id);
            let ch_idx = (doc.channels.len() + 1).min(usize::from(u16::MAX)) as u16;
            doc.channels
                .insert(ch_idx, (format!("0x{id:03X}:{msg_name}"), format!("can/dlc={dlc}")));
            if doc.frames.len() < MAX_TELEM_ITEMS {
                let mut tags = BTreeMap::new();
                tags.insert("tx_ecu".to_owned(), tx);
                tags.insert("msg_name".to_owned(), msg_name);
                tags.insert("dlc".to_owned(), dlc.to_string());
                doc.frames.push(TelemetryFrame {
                    timestamp_sec: 0.0,
                    channel: "can0".to_owned(),
                    id: format!("0x{id:03X}"),
                    payload_hex: "00".repeat((dlc as usize).min(64)),
                    fields: BTreeMap::new(),
                    tags,
                    unit: String::new(),
                    is_error: false,
                });
            }
        } else if let Some(rest) = line.strip_prefix("SG_ ") {
            saw_dbc = true;
            if doc.signals.len() >= MAX_TELEM_ITEMS {
                continue;
            }
            let Some((left, right)) = rest.split_once(':') else {
                continue;
            };
            let sig_name = left.split_whitespace().next().unwrap_or("Signal").to_owned();
            let mut start_bit = 0u16;
            let mut length = 8u16;
            let mut byte_order = 1u8;
            let mut is_signed = false;
            let mut scale = 1.0f64;
            let mut offset = 0.0f64;
            let mut min_v = 0.0f64;
            let mut max_v = 0.0f64;
            let mut unit = String::new();
            let mut receivers = "Vector__XXX".to_owned();

            let rtrim = right.trim();
            if let Some(bit_spec) = rtrim.split_whitespace().next()
                && let Some((sb, after_pipe)) = bit_spec.split_once('|')
            {
                start_bit = sb.parse().unwrap_or(0);
                let len_str: String = after_pipe.chars().take_while(char::is_ascii_digit).collect();
                length = len_str.parse().unwrap_or(8);
                if let Some((_, endian_sign)) = after_pipe.split_once('@') {
                    if endian_sign.starts_with('0') {
                        byte_order = 0;
                    }
                    if endian_sign.contains('-') {
                        is_signed = true;
                    }
                }
            }
            if let Some(p0) = rtrim.find('(')
                && let Some(p1) = rtrim[p0 + 1..].find(')')
                && let Some((sc, of)) = rtrim[p0 + 1..p0 + 1 + p1].split_once(',')
            {
                scale = sc.trim().parse().unwrap_or(1.0);
                offset = of.trim().parse().unwrap_or(0.0);
            }
            if let Some(b0) = rtrim.find('[')
                && let Some(b1) = rtrim[b0 + 1..].find(']')
                && let Some((mn, mx)) = rtrim[b0 + 1..b0 + 1 + b1].split_once('|')
            {
                min_v = mn.trim().parse().unwrap_or(0.0);
                max_v = mx.trim().parse().unwrap_or(0.0);
            }
            if let Some(q0) = rtrim.find('"')
                && let Some(q1) = rtrim[q0 + 1..].find('"')
            {
                rtrim[q0 + 1..q0 + 1 + q1].clone_into(&mut unit);
                let after_unit = rtrim[q0 + 1 + q1 + 1..].trim();
                if !after_unit.is_empty() {
                    after_unit.clone_into(&mut receivers);
                }
            }

            doc.signals.push(CanSignal {
                name: sig_name,
                msg_id: cur_msg_id.unwrap_or(0),
                start_bit,
                length,
                byte_order,
                is_signed,
                scale,
                offset,
                min: min_v,
                max: max_v,
                unit,
                receivers,
            });
        } else if let Some(rest) = line.strip_prefix("CM_") {
            saw_dbc = true;
            if doc.comments.len() < MAX_TELEM_ITEMS {
                doc.comments.push(rest.trim().trim_end_matches(';').to_owned());
            }
        }
    }

    if !saw_dbc {
        return Err(Error::codec("dbc", "no valid DBC VERSION/BO_/SG_ records found"));
    }
    Ok(doc)
}

#[expect(clippy::too_many_lines, reason = "parses Vector CAN ASCII header, base hex/dec, CANFD, ErrorFrame, and classic CAN frames")]
fn parse_canasc(text: &str) -> Result<TelemetryDoc> {
    let mut doc = TelemetryDoc::new("Vector CAN Trace (ASC)");
    let mut saw_header = false;
    let mut is_base_dec = false;

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with("//") {
            let c = line.trim_start_matches('/').trim();
            if !c.is_empty() && doc.comments.len() < MAX_TELEM_ITEMS {
                doc.comments.push(c.to_owned());
            }
            continue;
        }
        if line.starts_with("date ")
            || line.starts_with("base ")
            || line.starts_with("Begin Triggerblock")
            || line.starts_with("End TriggerBlock")
            || line.starts_with("no internal events")
        {
            saw_header = true;
            if let Some(rest) = line.strip_prefix("date ") {
                doc.metadata.insert("canasc.date".to_owned(), rest.trim().to_owned());
            }
            if let Some(rest) = line.strip_prefix("base ") {
                let base_tok = rest.split_whitespace().next().unwrap_or("");
                is_base_dec = base_tok.eq_ignore_ascii_case("dec");
            }
            continue;
        }

        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 3 {
            continue;
        }
        let Ok(ts) = parts[0].parse::<f64>() else {
            continue;
        };
        if !ts.is_finite() {
            continue;
        }
        if doc.frames.len() >= MAX_TELEM_ITEMS {
            continue;
        }
        // Handle Vector CAN FD frames: <ts> CANFD <ch> <dir> <id> <brs> <esi> <dlc> <data_len> <b0> ...
        if parts[1].eq_ignore_ascii_case("CANFD") && parts.len() >= 9 {
            let ch = if parts[2].to_ascii_lowercase().starts_with("can") {
                parts[2].to_owned()
            } else {
                format!("can{}", parts[2])
            };
            let dir = parts[3].to_owned();
            let can_id = normalize_can_id_radix(parts[4], is_base_dec);
            let data_len = parts[8].parse::<usize>().unwrap_or(0).min(64);
            let mut hex_bytes = String::with_capacity(data_len * 2);
            for b in parts.iter().skip(9).take(data_len) {
                let _ = write!(hex_bytes, "{:02X}", u8::from_str_radix(b, 16).unwrap_or(0));
            }
            let mut tags = BTreeMap::new();
            tags.insert("dir".to_owned(), dir);
            tags.insert("canfd".to_owned(), "true".to_owned());
            let mut fields = BTreeMap::new();
            fields.insert("dlc".to_owned(), data_len as f64);
            if let Some(b0_hex) = hex_bytes.get(0..2)
                && let Ok(b0) = u8::from_str_radix(b0_hex, 16)
            {
                fields.insert("byte0".to_owned(), f64::from(b0));
            }
            doc.frames.push(TelemetryFrame {
                timestamp_sec: ts,
                channel: ch,
                id: can_id,
                payload_hex: hex_bytes,
                fields,
                tags,
                unit: String::new(),
                is_error: false,
            });
            continue;
        }
        let ch = if parts[1].to_ascii_lowercase().starts_with("can") {
            parts[1].to_owned()
        } else {
            format!("can{}", parts[1])
        };
        if parts[2].eq_ignore_ascii_case("ErrorFrame") {
            doc.frames.push(TelemetryFrame {
                timestamp_sec: ts,
                channel: ch,
                id: "ERROR".to_owned(),
                payload_hex: String::new(),
                fields: BTreeMap::new(),
                tags: BTreeMap::new(),
                unit: String::new(),
                is_error: true,
            });
            continue;
        }
        if parts.len() < 6 {
            continue;
        }
        let can_id = normalize_can_id_radix(parts[2], is_base_dec);
        let dir = parts[3].to_owned();
        // Format: <ts> <ch> <id> <Rx|Tx> d <dlc> <b0> <b1> ...
        let (dlc_idx, data_start) = if parts[4].eq_ignore_ascii_case("d") || parts[4].eq_ignore_ascii_case("r") {
            (5usize, 6usize)
        } else {
            (4usize, 5usize)
        };
        let dlc = parts.get(dlc_idx).and_then(|s| s.parse::<usize>().ok()).unwrap_or(0).min(64);
        let mut hex_bytes = String::with_capacity(dlc * 2);
        for b in parts.iter().skip(data_start).take(dlc) {
            let _ = write!(hex_bytes, "{:02X}", u8::from_str_radix(b, 16).unwrap_or(0));
        }
        let mut tags = BTreeMap::new();
        tags.insert("dir".to_owned(), dir);
        let mut fields = BTreeMap::new();
        fields.insert("dlc".to_owned(), dlc as f64);
        if let Some(b0_hex) = hex_bytes.get(0..2)
            && let Ok(b0) = u8::from_str_radix(b0_hex, 16)
        {
            fields.insert("byte0".to_owned(), f64::from(b0));
        }
        doc.frames.push(TelemetryFrame {
            timestamp_sec: ts,
            channel: ch,
            id: can_id,
            payload_hex: hex_bytes,
            fields,
            tags,
            unit: String::new(),
            is_error: false,
        });
    }

    if !saw_header && doc.frames.is_empty() {
        return Err(Error::codec("canasc", "no valid Vector CAN ASCII header or frames found"));
    }
    Ok(doc)
}

fn parse_candump(text: &str) -> Result<TelemetryDoc> {
    let mut doc = TelemetryDoc::new("SocketCAN Log");

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(c) = line.strip_prefix('#') {
            let trimmed = c.trim();
            if !trimmed.is_empty() && doc.comments.len() < MAX_TELEM_ITEMS {
                doc.comments.push(trimmed.to_owned());
            }
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 3 || !parts[0].starts_with('(') || !parts[0].ends_with(')') {
            continue;
        }
        let ts_str = &parts[0][1..parts[0].len() - 1];
        let Ok(ts) = ts_str.parse::<f64>() else {
            continue;
        };
        if !ts.is_finite() {
            continue;
        }
        let iface = parts[1].to_owned();
        let (id_hex, data_hex, is_canfd) = if let Some((id_h, rest)) = parts[2].split_once("##") {
            // SocketCAN CAN FD: ID##<1-hex-flags><hex-payload>
            let payload_slice = rest.chars().next().map_or("", |c| &rest[c.len_utf8()..]);
            (id_h, payload_slice, true)
        } else if let Some((id_h, rest)) = parts[2].split_once('#') {
            (id_h, rest, false)
        } else {
            continue;
        };
        if doc.frames.len() >= MAX_TELEM_ITEMS {
            continue;
        }
        let raw_id = u32::from_str_radix(id_hex, 16).unwrap_or(0);
        // SocketCAN CAN_ERR_FLAG is bit 29 (0x20000000)
        let is_error = (raw_id & 0x2000_0000) != 0;
        let payload = data_hex
            .chars()
            .filter(char::is_ascii_hexdigit)
            .collect::<String>()
            .to_ascii_uppercase();
        let mut fields = BTreeMap::new();
        fields.insert("dlc".to_owned(), (payload.len() / 2) as f64);
        if let Some(b0_hex) = payload.get(0..2)
            && let Ok(b0) = u8::from_str_radix(b0_hex, 16)
        {
            fields.insert("byte0".to_owned(), f64::from(b0));
        }
        let mut tags = BTreeMap::new();
        if is_canfd {
            tags.insert("canfd".to_owned(), "true".to_owned());
        }
        doc.frames.push(TelemetryFrame {
            timestamp_sec: ts,
            channel: iface,
            id: normalize_can_id(id_hex),
            payload_hex: payload,
            fields,
            tags,
            unit: String::new(),
            is_error,
        });
    }

    if doc.frames.is_empty() {
        return Err(Error::codec("candump", "no valid SocketCAN '(ts) iface ID#HEX' lines found"));
    }
    Ok(doc)
}

fn parse_mcap(bytes: &[u8]) -> Result<TelemetryDoc> {
    if bytes.len() < 16 || &bytes[0..8] != MCAP_MAGIC {
        return Err(Error::codec("mcap", "invalid MCAP header (missing \\x89MCAP0\\r\\n magic)"));
    }
    let mut doc = TelemetryDoc::new("ROS 2 MCAP Recording");
    parse_mcap_records(&bytes[8..], &mut doc, 0);

    if doc.channels.is_empty() && doc.frames.is_empty() && doc.gps_points.is_empty() && doc.metadata.is_empty() {
        return Err(Error::codec("mcap", "MCAP file contains no valid header, channel, or message records"));
    }
    Ok(doc)
}

#[expect(clippy::too_many_lines, reason = "parses Foxglove/ROS 2 binary MCAP header, schema, channel, message, and uncompressed chunk records safely")]
fn parse_mcap_records(stream: &[u8], doc: &mut TelemetryDoc, depth: u8) {
    let mut pos = 0usize;
    let mut records = 0usize;

    while pos + 9 <= stream.len() && records < MAX_TELEM_ITEMS * 2 {
        if pos + 8 <= stream.len() && &stream[pos..pos + 8] == MCAP_MAGIC {
            break;
        }
        let opcode = stream[pos];
        let rec_len = u64::from_le_bytes([
            stream[pos + 1],
            stream[pos + 2],
            stream[pos + 3],
            stream[pos + 4],
            stream[pos + 5],
            stream[pos + 6],
            stream[pos + 7],
            stream[pos + 8],
        ]);
        pos += 9;
        records += 1;
        let Ok(len_usize) = usize::try_from(rec_len) else {
            break;
        };
        let Some(end) = pos.checked_add(len_usize).filter(|&e| e <= stream.len()) else {
            break;
        };
        let data = &stream[pos..end];
        pos = end;

        match opcode {
            0x01 => {
                // Header: profile(string), library(string)
                let mut cur = 0usize;
                if let Some(profile) = read_mcap_string(data, &mut cur)
                    && !profile.is_empty()
                {
                    doc.metadata.insert("mcap.profile".to_owned(), profile);
                }
                if let Some(library) = read_mcap_string(data, &mut cur)
                    && !library.is_empty()
                {
                    doc.metadata.insert("mcap.library".to_owned(), library);
                }
            }
            0x03 => {
                // Schema: id(u16), name(string), encoding(string), data(bytes)
                if data.len() >= 2 {
                    let mut cur = 2usize;
                    if let Some(sname) = read_mcap_string(data, &mut cur)
                        && !sname.is_empty()
                        && !doc.nodes.contains(&sname)
                    {
                        doc.nodes.push(sname);
                    }
                }
            }
            0x04 => {
                // Channel: id(u16), schema_id(u16), topic(string), message_encoding(string), metadata(map)
                if data.len() >= 4 {
                    let cid = u16::from_le_bytes([data[0], data[1]]);
                    let mut cur = 4usize;
                    let topic = read_mcap_string(data, &mut cur).unwrap_or_else(|| format!("/ch_{cid}"));
                    let enc = read_mcap_string(data, &mut cur).unwrap_or_else(|| "json".to_owned());
                    doc.channels.insert(cid, (topic, enc));
                }
            }
            0x05 => {
                // Message: channel_id(u16), sequence(u32), log_time(u64 ns), publish_time(u64 ns), payload(rest)
                if data.len() >= 22 && doc.frames.len() < MAX_TELEM_ITEMS {
                    let cid = u16::from_le_bytes([data[0], data[1]]);
                    let seq = u32::from_le_bytes([data[2], data[3], data[4], data[5]]);
                    let log_ns = u64::from_le_bytes([
                        data[6], data[7], data[8], data[9], data[10], data[11], data[12], data[13],
                    ]);
                    let payload = &data[22..];
                    let topic = doc
                        .channels
                        .get(&cid)
                        .map_or_else(|| format!("/ch_{cid}"), |(t, _)| t.clone());
                    let ts_sec = (log_ns as f64) / 1_000_000_000.0;
                    let mut fields = BTreeMap::new();
                    fields.insert("seq".to_owned(), f64::from(seq));
                    fields.insert("bytes".to_owned(), payload.len() as f64);
                    let mut frame_id = topic.clone();
                    let mut hex_override: Option<String> = None;
                    let mut is_error = false;
                    // Extract JSON payload fields, nested `fields`, error flag, id/hex, or GNSS fix
                    if let Ok(val) = serde_json::from_slice::<serde_json::Value>(payload)
                        && let Some(obj) = val.as_object()
                    {
                        if let Some(err_b) = obj.get("error").and_then(serde_json::Value::as_bool) {
                            is_error = err_b;
                        }
                        if let Some(id_s) = obj.get("id").and_then(serde_json::Value::as_str)
                            && !id_s.is_empty()
                        {
                            id_s.clone_into(&mut frame_id);
                        }
                        if let Some(hx_s) = obj.get("hex").and_then(serde_json::Value::as_str)
                            && !hx_s.is_empty()
                        {
                            hex_override = Some(hx_s.to_owned());
                        }
                        if let Some(nested) = obj.get("fields").and_then(serde_json::Value::as_object) {
                            for (k, v) in nested.iter().take(16) {
                                if let Some(num) = v.as_f64().filter(|n| n.is_finite()) {
                                    fields.insert(k.clone(), num);
                                }
                            }
                        }
                        for (k, v) in obj.iter().take(12) {
                            if let Some(num) = v.as_f64().filter(|n| n.is_finite()) {
                                fields.insert(k.clone(), num);
                            }
                        }
                        // Reconstruct GNSS point when MCAP carries /gnss/fix payloads
                        if let (Some(lat), Some(lon)) = (
                            obj.get("lat").and_then(serde_json::Value::as_f64).filter(|n| n.is_finite()),
                            obj.get("lon").and_then(serde_json::Value::as_f64).filter(|n| n.is_finite()),
                        ) && doc.gps_points.len() < MAX_TELEM_ITEMS
                        {
                            let alt_m = obj.get("alt_m").and_then(serde_json::Value::as_f64).filter(|n| n.is_finite()).unwrap_or(0.0);
                            let speed_mps = obj.get("speed_mps").and_then(serde_json::Value::as_f64).filter(|n| n.is_finite()).unwrap_or(0.0);
                            let checksum_ok = obj.get("checksum_ok").and_then(serde_json::Value::as_bool).unwrap_or(!is_error);
                            let dp = obj
                                .get("precision_decimals")
                                .and_then(serde_json::Value::as_u64)
                                .map_or_else(
                                    || decimal_places(&format!("{lat:.6}")).max(decimal_places(&format!("{lon:.6}"))),
                                    |d| d.min(8) as u8,
                                );
                            doc.gps_points.push(GpsPoint {
                                seq,
                                timestamp_sec: ts_sec,
                                lat,
                                lon,
                                alt_m,
                                speed_mps,
                                command: 16,
                                frame_type: 3,
                                sentence_type: "MCAP_GNSS".to_owned(),
                                checksum_ok,
                                precision_decimals: dp,
                            });
                        }
                    }
                    let payload_hex = hex_override.unwrap_or_else(|| {
                        let mut hex_preview = String::with_capacity(payload.len().min(32) * 2);
                        for b in payload.iter().take(32) {
                            let _ = write!(hex_preview, "{b:02X}");
                        }
                        hex_preview
                    });
                    doc.frames.push(TelemetryFrame {
                        timestamp_sec: ts_sec,
                        channel: topic,
                        id: frame_id,
                        payload_hex,
                        fields,
                        tags: BTreeMap::new(),
                        unit: String::new(),
                        is_error,
                    });
                }
            }
            0x06 if depth < 2 => {
                // Chunk: msg_start_time(8), msg_end_time(8), uncompressed_size(8), uncompressed_crc(4), compression(string), records(bytes)
                if data.len() >= 32 {
                    let mut cur = 28usize;
                    if let Some(comp) = read_mcap_string(data, &mut cur)
                        && (comp.is_empty() || comp.eq_ignore_ascii_case("none"))
                        && cur + 8 <= data.len()
                    {
                        let rlen = u64::from_le_bytes([
                            data[cur],
                            data[cur + 1],
                            data[cur + 2],
                            data[cur + 3],
                            data[cur + 4],
                            data[cur + 5],
                            data[cur + 6],
                            data[cur + 7],
                        ]);
                        cur += 8;
                        if let Ok(rlen_u) = usize::try_from(rlen)
                            && let Some(rend) = cur.checked_add(rlen_u).filter(|&e| e <= data.len())
                        {
                            parse_mcap_records(&data[cur..rend], doc, depth + 1);
                        }
                    }
                }
            }
            0x02 => break, // Footer
            _ => {}
        }
    }
}

fn read_mcap_string(buf: &[u8], cur: &mut usize) -> Option<String> {
    if *cur + 4 > buf.len() {
        return None;
    }
    let len = u32::from_le_bytes([buf[*cur], buf[*cur + 1], buf[*cur + 2], buf[*cur + 3]]) as usize;
    *cur += 4;
    let end = cur.checked_add(len).filter(|&e| e <= buf.len())?;
    let s = String::from_utf8_lossy(&buf[*cur..end]).into_owned();
    *cur = end;
    Some(s)
}

fn parse_urdf(text: &str) -> Result<TelemetryDoc> {
    let mut reader = Reader::from_str(text);
    reader.config_mut().trim_text(true);
    let mut doc = TelemetryDoc::new("ROS URDF Robot");
    let mut saw_robot = false;
    let mut cur_link: Option<RobotLink> = None;
    let mut cur_joint: Option<RobotJoint> = None;
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let tag = String::from_utf8_lossy(e.local_name().as_ref()).into_owned();
                let attrs = collect_xml_attrs(&e);
                match tag.as_str() {
                    "robot" => {
                        saw_robot = true;
                        doc.name = attrs.get("name").cloned().unwrap_or_else(|| "robot".to_owned());
                    }
                    "link" => {
                        cur_link = Some(RobotLink {
                            name: attrs
                                .get("name")
                                .cloned()
                                .unwrap_or_else(|| format!("link_{}", doc.links.len())),
                            mass_kg: None,
                            visual_geom: String::new(),
                        });
                    }
                    "joint" => {
                        cur_joint = Some(RobotJoint {
                            name: attrs
                                .get("name")
                                .cloned()
                                .unwrap_or_else(|| format!("joint_{}", doc.joints.len())),
                            joint_type: attrs
                                .get("type")
                                .cloned()
                                .unwrap_or_else(|| "fixed".to_owned()),
                            parent: String::new(),
                            child: String::new(),
                            origin_xyz: [0.0, 0.0, 0.0],
                            lower: None,
                            upper: None,
                            effort: None,
                            velocity: None,
                        });
                    }
                    _ => apply_urdf_child_attrs(&tag, &attrs, cur_link.as_mut(), cur_joint.as_mut()),
                }
            }
            Ok(Event::Empty(e)) => {
                let tag = String::from_utf8_lossy(e.local_name().as_ref()).into_owned();
                let attrs = collect_xml_attrs(&e);
                if tag == "robot" {
                    saw_robot = true;
                    doc.name = attrs.get("name").cloned().unwrap_or_else(|| "robot".to_owned());
                } else if tag == "link" && doc.links.len() < MAX_TELEM_ITEMS {
                    doc.links.push(RobotLink {
                        name: attrs
                            .get("name")
                            .cloned()
                            .unwrap_or_else(|| format!("link_{}", doc.links.len())),
                        mass_kg: None,
                        visual_geom: String::new(),
                    });
                } else {
                    apply_urdf_child_attrs(&tag, &attrs, cur_link.as_mut(), cur_joint.as_mut());
                }
            }
            Ok(Event::Comment(c)) => {
                let comment = String::from_utf8_lossy(c.as_ref()).trim().to_owned();
                if !comment.is_empty() && doc.comments.len() < MAX_TELEM_ITEMS {
                    doc.comments.push(comment);
                }
            }
            Ok(Event::End(e)) => {
                let tag = String::from_utf8_lossy(e.local_name().as_ref()).into_owned();
                if tag == "link"
                    && let Some(link) = cur_link.take()
                    && doc.links.len() < MAX_TELEM_ITEMS
                {
                    doc.links.push(link);
                } else if tag == "joint"
                    && let Some(joint) = cur_joint.take()
                    && doc.joints.len() < MAX_TELEM_ITEMS
                {
                    doc.joints.push(joint);
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(Error::codec("urdf", format!("malformed URDF XML: {e}"))),
            _ => {}
        }
        buf.clear();
    }

    if !saw_robot {
        return Err(Error::codec("urdf", "missing URDF <robot> root element"));
    }
    Ok(doc)
}

fn apply_urdf_child_attrs(
    tag: &str,
    attrs: &BTreeMap<String, String>,
    cur_link: Option<&mut RobotLink>,
    cur_joint: Option<&mut RobotJoint>,
) {
    match tag {
        "mass" => {
            if let Some(link) = cur_link
                && let Some(v) = attrs.get("value").and_then(|s| s.parse::<f64>().ok()).filter(|v| v.is_finite())
            {
                link.mass_kg = Some(v);
            }
        }
        "box" | "cylinder" | "sphere" | "mesh" => {
            if let Some(link) = cur_link
                && link.visual_geom.is_empty()
            {
                tag.clone_into(&mut link.visual_geom);
            }
        }
        "parent" => {
            if let Some(j) = cur_joint
                && let Some(l) = attrs.get("link")
            {
                j.parent.clone_from(l);
            }
        }
        "child" => {
            if let Some(j) = cur_joint
                && let Some(l) = attrs.get("link")
            {
                j.child.clone_from(l);
            }
        }
        "origin" => {
            if let Some(j) = cur_joint
                && let Some(xyz) = attrs.get("xyz")
            {
                let nums: Vec<f64> = xyz
                    .split_whitespace()
                    .filter_map(|s| s.parse::<f64>().ok())
                    .filter(|v| v.is_finite())
                    .collect();
                if nums.len() >= 3 {
                    j.origin_xyz = [nums[0], nums[1], nums[2]];
                }
            }
        }
        "limit" => {
            if let Some(j) = cur_joint {
                if let Some(v) = attrs.get("lower").and_then(|s| s.parse::<f64>().ok()).filter(|v| v.is_finite()) {
                    j.lower = Some(v);
                }
                if let Some(v) = attrs.get("upper").and_then(|s| s.parse::<f64>().ok()).filter(|v| v.is_finite()) {
                    j.upper = Some(v);
                }
                if let Some(v) = attrs.get("effort").and_then(|s| s.parse::<f64>().ok()).filter(|v| v.is_finite()) {
                    j.effort = Some(v);
                }
                if let Some(v) = attrs.get("velocity").and_then(|s| s.parse::<f64>().ok()).filter(|v| v.is_finite()) {
                    j.velocity = Some(v);
                }
            }
        }
        _ => {}
    }
}

#[expect(clippy::too_many_lines, reason = "parses Gazebo SDF world/model XML links, joints, masses, sensors, and limits")]
fn parse_gazebo_sdf(text: &str) -> Result<TelemetryDoc> {
    let mut reader = Reader::from_str(text);
    reader.config_mut().trim_text(true);
    let mut doc = TelemetryDoc::new("Gazebo SDF World");
    let mut saw_sdf = false;
    let mut cur_link: Option<RobotLink> = None;
    let mut cur_joint: Option<RobotJoint> = None;
    let mut cur_tag = String::new();
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let tag = String::from_utf8_lossy(e.local_name().as_ref()).into_owned();
                let attrs = collect_xml_attrs(&e);
                cur_tag.clone_from(&tag);
                match tag.as_str() {
                    "sdf" => {
                        saw_sdf = true;
                        if let Some(ver) = attrs.get("version") {
                            doc.metadata.insert("sdf.version".to_owned(), ver.clone());
                        }
                    }
                    "world" | "model" => {
                        if doc.name.is_empty()
                            && let Some(n) = attrs.get("name")
                        {
                            doc.name.clone_from(n);
                        }
                    }
                    "link" => {
                        cur_link = Some(RobotLink {
                            name: attrs
                                .get("name")
                                .cloned()
                                .unwrap_or_else(|| format!("link_{}", doc.links.len())),
                            mass_kg: None,
                            visual_geom: String::new(),
                        });
                    }
                    "joint" => {
                        cur_joint = Some(RobotJoint {
                            name: attrs
                                .get("name")
                                .cloned()
                                .unwrap_or_else(|| format!("joint_{}", doc.joints.len())),
                            joint_type: attrs
                                .get("type")
                                .cloned()
                                .unwrap_or_else(|| "fixed".to_owned()),
                            parent: String::new(),
                            child: String::new(),
                            origin_xyz: [0.0, 0.0, 0.0],
                            lower: None,
                            upper: None,
                            effort: None,
                            velocity: None,
                        });
                    }
                    "sensor" => {
                        if let Some(sname) = attrs.get("name")
                            && !doc.nodes.contains(sname)
                        {
                            doc.nodes.push(sname.clone());
                        }
                    }
                    "box" | "cylinder" | "sphere" | "mesh" => {
                        if let Some(l) = cur_link.as_mut()
                            && l.visual_geom.is_empty()
                        {
                            l.visual_geom.clone_from(&tag);
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                let tag = String::from_utf8_lossy(e.local_name().as_ref()).into_owned();
                let attrs = collect_xml_attrs(&e);
                match tag.as_str() {
                    "sdf" => {
                        saw_sdf = true;
                        if let Some(ver) = attrs.get("version") {
                            doc.metadata.insert("sdf.version".to_owned(), ver.clone());
                        }
                    }
                    "link" if doc.links.len() < MAX_TELEM_ITEMS => {
                        doc.links.push(RobotLink {
                            name: attrs
                                .get("name")
                                .cloned()
                                .unwrap_or_else(|| format!("link_{}", doc.links.len())),
                            mass_kg: None,
                            visual_geom: String::new(),
                        });
                    }
                    "sensor" => {
                        if let Some(sname) = attrs.get("name")
                            && !doc.nodes.contains(sname)
                        {
                            doc.nodes.push(sname.clone());
                        }
                    }
                    "box" | "cylinder" | "sphere" | "mesh" => {
                        if let Some(l) = cur_link.as_mut()
                            && l.visual_geom.is_empty()
                        {
                            l.visual_geom.clone_from(&tag);
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(t)) => {
                let val = t.unescape().unwrap_or_default().trim().to_owned();
                if val.is_empty() {
                    continue;
                }
                match cur_tag.as_str() {
                    "mass" => {
                        if let Some(l) = cur_link.as_mut()
                            && let Ok(v) = val.parse::<f64>()
                            && v.is_finite()
                        {
                            l.mass_kg = Some(v);
                        }
                    }
                    "parent" => {
                        if let Some(j) = cur_joint.as_mut() {
                            j.parent = val;
                        }
                    }
                    "child" => {
                        if let Some(j) = cur_joint.as_mut() {
                            j.child = val;
                        }
                    }
                    "lower" => {
                        if let Some(j) = cur_joint.as_mut()
                            && let Ok(v) = val.parse::<f64>()
                            && v.is_finite()
                        {
                            j.lower = Some(v);
                        }
                    }
                    "upper" => {
                        if let Some(j) = cur_joint.as_mut()
                            && let Ok(v) = val.parse::<f64>()
                            && v.is_finite()
                        {
                            j.upper = Some(v);
                        }
                    }
                    "effort" => {
                        if let Some(j) = cur_joint.as_mut()
                            && let Ok(v) = val.parse::<f64>()
                            && v.is_finite()
                        {
                            j.effort = Some(v);
                        }
                    }
                    "velocity" => {
                        if let Some(j) = cur_joint.as_mut()
                            && let Ok(v) = val.parse::<f64>()
                            && v.is_finite()
                        {
                            j.velocity = Some(v);
                        }
                    }
                    "pose" => {
                        if let Some(j) = cur_joint.as_mut() {
                            let nums: Vec<f64> = val
                                .split_whitespace()
                                .filter_map(|s| s.parse::<f64>().ok())
                                .filter(|v| v.is_finite())
                                .collect();
                            if nums.len() >= 3 {
                                j.origin_xyz = [nums[0], nums[1], nums[2]];
                            }
                        }
                    }
                    "gravity" => {
                        doc.metadata.insert("sdf.gravity".to_owned(), val);
                    }
                    _ => {}
                }
            }
            Ok(Event::Comment(c)) => {
                let comment = String::from_utf8_lossy(c.as_ref()).trim().to_owned();
                if !comment.is_empty() && doc.comments.len() < MAX_TELEM_ITEMS {
                    doc.comments.push(comment);
                }
            }
            Ok(Event::End(e)) => {
                let tag = String::from_utf8_lossy(e.local_name().as_ref()).into_owned();
                cur_tag.clear();
                if tag == "link"
                    && let Some(link) = cur_link.take()
                    && doc.links.len() < MAX_TELEM_ITEMS
                {
                    doc.links.push(link);
                } else if tag == "joint"
                    && let Some(joint) = cur_joint.take()
                    && doc.joints.len() < MAX_TELEM_ITEMS
                {
                    doc.joints.push(joint);
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(Error::codec("gsdf", format!("malformed Gazebo SDF XML: {e}"))),
            _ => {}
        }
        buf.clear();
    }

    if !saw_sdf {
        return Err(Error::codec("gsdf", "missing Gazebo <sdf> root element"));
    }
    Ok(doc)
}

fn parse_nmea(text: &str) -> Result<TelemetryDoc> {
    let mut doc = TelemetryDoc::new("NMEA-0183 GNSS/IMU");
    let mut saw_nmea = false;

    for raw in text.lines() {
        let line = raw.trim();
        if !line.starts_with('$') || line.len() < 7 {
            continue;
        }
        saw_nmea = true;
        if doc.gps_points.len() >= MAX_TELEM_ITEMS {
            continue;
        }

        let (body, checksum_ok) = if let Some((b, cs_hex)) = line[1..].split_once('*') {
            let expected = b.bytes().fold(0u8, |acc, x| acc ^ x);
            let actual = u8::from_str_radix(cs_hex.get(0..2).unwrap_or(""), 16).ok();
            (b, actual == Some(expected))
        } else {
            (&line[1..], false)
        };

        let fields: Vec<&str> = body.split(',').collect();
        let stype = fields.first().copied().unwrap_or("");
        let kind_suffix = if stype.is_ascii() && stype.len() >= 3 {
            &stype[stype.len() - 3..]
        } else {
            stype
        };

        match kind_suffix {
            "GGA" if fields.len() >= 10 => {
                let ts = parse_nmea_time(fields[1]);
                let (lat, p_lat) = parse_nmea_coord(fields[2], fields[3]);
                let (lon, p_lon) = parse_nmea_coord(fields[4], fields[5]);
                let alt = fields[9].parse::<f64>().unwrap_or(0.0);
                doc.gps_points.push(GpsPoint {
                    seq: doc.gps_points.len() as u32,
                    timestamp_sec: ts,
                    lat,
                    lon,
                    alt_m: if alt.is_finite() { alt } else { 0.0 },
                    speed_mps: 0.0,
                    command: 16,
                    frame_type: 3,
                    sentence_type: stype.to_owned(),
                    checksum_ok,
                    precision_decimals: p_lat.max(p_lon),
                });
            }
            "RMC" if fields.len() >= 8 => {
                let ts = parse_nmea_time(fields[1]);
                let (lat, p_lat) = parse_nmea_coord(fields[3], fields[4]);
                let (lon, p_lon) = parse_nmea_coord(fields[5], fields[6]);
                let speed_kn = fields[7].parse::<f64>().unwrap_or(0.0);
                let speed_mps = if speed_kn.is_finite() {
                    round3(speed_kn * 0.514_444)
                } else {
                    0.0
                };
                doc.gps_points.push(GpsPoint {
                    seq: doc.gps_points.len() as u32,
                    timestamp_sec: ts,
                    lat,
                    lon,
                    alt_m: 0.0,
                    speed_mps,
                    command: 16,
                    frame_type: 3,
                    sentence_type: stype.to_owned(),
                    checksum_ok,
                    precision_decimals: p_lat.max(p_lon),
                });
            }
            _ => {
                // Other valid NMEA sentences (VTG, HDG, etc.) recorded as telemetry frames
                let mut flds = BTreeMap::new();
                for (idx, tok) in fields.iter().enumerate().skip(1) {
                    if let Ok(v) = tok.parse::<f64>()
                        && v.is_finite()
                    {
                        flds.insert(format!("f{idx}"), v);
                    }
                }
                doc.frames.push(TelemetryFrame {
                    timestamp_sec: doc.frames.len() as f64,
                    channel: stype.to_owned(),
                    id: stype.to_owned(),
                    payload_hex: String::new(),
                    fields: flds,
                    tags: BTreeMap::new(),
                    unit: if kind_suffix == "VTG" { "kn".to_owned() } else { String::new() },
                    is_error: !checksum_ok,
                });
            }
        }
    }

    if !saw_nmea {
        return Err(Error::codec("nmea", "no valid NMEA-0183 '$' sentences found"));
    }
    Ok(doc)
}

fn parse_nmea_time(hhmmss: &str) -> f64 {
    if !hhmmss.is_ascii() || hhmmss.len() < 6 {
        return 0.0;
    }
    let hh = hhmmss[0..2].parse::<f64>().unwrap_or(0.0);
    let mm = hhmmss[2..4].parse::<f64>().unwrap_or(0.0);
    let ss = hhmmss[4..].parse::<f64>().unwrap_or(0.0);
    hh * 3600.0 + mm * 60.0 + ss
}

fn parse_nmea_coord(ddmm: &str, hemi: &str) -> (f64, u8) {
    let Ok(val) = ddmm.parse::<f64>() else {
        return (0.0, 0);
    };
    if !val.is_finite() {
        return (0.0, 0);
    }
    let deg = (val / 100.0).floor();
    let min = val - deg * 100.0;
    let mut dec = deg + min / 60.0;
    if hemi.eq_ignore_ascii_case("S") || hemi.eq_ignore_ascii_case("W") {
        dec = -dec;
    }
    let frac_digits = ddmm
        .split_once('.')
        .map_or(0usize, |(_, f)| f.trim_end_matches('0').len());
    // In DDMM.MMMM, 4 decimal minutes ~ 6 decimal degrees
    let approx_dp = frac_digits.saturating_add(1).min(8) as u8;
    (dec, approx_dp)
}

fn split_influx_lp_line(line: &str) -> Option<(&str, &str, Option<&str>)> {
    let bytes = line.as_bytes();
    let mut i = 0usize;
    let mut escaped = false;
    // 1. measurement + tags (unquoted, may have escaped spaces `\ `)
    while i < bytes.len() {
        let b = bytes[i];
        if escaped {
            escaped = false;
        } else if b == b'\\' {
            escaped = true;
        } else if b == b' ' || b == b'\t' {
            break;
        }
        i += 1;
    }
    let meas_tags = &line[..i];
    while i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b'\t') {
        i += 1;
    }
    if i >= bytes.len() {
        return None;
    }
    // 2. field set (may contain double-quoted strings with spaces)
    let f_start = i;
    let mut in_quotes = false;
    escaped = false;
    while i < bytes.len() {
        let b = bytes[i];
        if escaped {
            escaped = false;
        } else if b == b'\\' {
            escaped = true;
        } else if b == b'"' {
            in_quotes = !in_quotes;
        } else if !in_quotes && (b == b' ' || b == b'\t') {
            break;
        }
        i += 1;
    }
    let fields_str = &line[f_start..i];
    let ts_str = line[i..].trim();
    Some((meas_tags, fields_str, if ts_str.is_empty() { None } else { Some(ts_str) }))
}

fn parse_influx_lp(text: &str) -> Result<TelemetryDoc> {
    let mut doc = TelemetryDoc::new("InfluxDB Line Protocol");
    let mut raw_timestamps: Vec<i64> = Vec::new();

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(c) = line.strip_prefix('#') {
            let trimmed = c.trim();
            if !trimmed.is_empty() && doc.comments.len() < MAX_TELEM_ITEMS {
                doc.comments.push(trimmed.to_owned());
            }
            continue;
        }
        let Some((meas_tags, fields_str, ts_opt)) = split_influx_lp_line(line) else {
            continue;
        };
        if !fields_str.contains('=') {
            continue;
        }
        let ts_raw = ts_opt.and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);

        let mut mt_iter = meas_tags.split(',');
        let measurement = mt_iter.next().unwrap_or("metric").to_owned();
        let mut tags = BTreeMap::new();
        for kv in mt_iter {
            if let Some((k, v)) = kv.split_once('=') {
                tags.insert(k.to_owned(), v.to_owned());
            }
        }
        let mut fields = BTreeMap::new();
        let mut is_error = false;
        let mut unit = String::new();
        for kv in fields_str.split(',') {
            if let Some((k, raw_v)) = kv.split_once('=') {
                let clean = raw_v.trim_end_matches(['i', 'u']).trim_matches('"');
                if clean.eq_ignore_ascii_case("nan") || clean.eq_ignore_ascii_case("inf") {
                    is_error = true;
                } else if let Ok(v) = clean.parse::<f64>()
                    && v.is_finite()
                {
                    fields.insert(k.to_owned(), v);
                } else if k.eq_ignore_ascii_case("unit") {
                    clean.clone_into(&mut unit);
                }
            }
        }
        if let Some(u) = tags.get("unit")
            && unit.is_empty()
        {
            unit.clone_from(u);
        }
        if (!fields.is_empty() || is_error) && doc.frames.len() < MAX_TELEM_ITEMS {
            raw_timestamps.push(ts_raw);
            doc.frames.push(TelemetryFrame {
                timestamp_sec: 0.0,
                channel: measurement.clone(),
                id: measurement,
                payload_hex: String::new(),
                fields,
                tags,
                unit,
                is_error,
            });
        }
    }

    if doc.frames.is_empty() {
        return Err(Error::codec("influxlp", "no valid InfluxDB Line Protocol points found"));
    }

    // Infer consistent file-wide InfluxDB timestamp precision (ns default, or epoch us/ms/s)
    let has_zero = raw_timestamps.contains(&0);
    let max_abs = raw_timestamps.iter().map(|t| t.unsigned_abs()).max().unwrap_or(0);
    let min_nonzero = raw_timestamps
        .iter()
        .filter(|&&t| t != 0)
        .map(|t| t.unsigned_abs())
        .min()
        .unwrap_or(0);
    let divisor = if max_abs >= 1_000_000_000_000_000_000 {
        1_000_000_000.0 // epoch ns
    } else if !has_zero && min_nonzero >= 1_000_000_000_000_000 {
        1_000_000.0 // epoch us
    } else if !has_zero && min_nonzero >= 1_000_000_000_000 {
        1_000.0 // epoch ms
    } else if !has_zero && (1_200_000_000..=2_500_000_000).contains(&min_nonzero) && max_abs <= 2_500_000_000 {
        1.0 // epoch s
    } else {
        1_000_000_000.0 // default InfluxDB Line Protocol nanosecond precision (incl. rebased t=0)
    };
    for (frame, raw_ts) in doc.frames.iter_mut().zip(raw_timestamps) {
        frame.timestamp_sec = round6((raw_ts as f64) / divisor);
    }

    Ok(doc)
}

fn parse_waypoints(text: &str) -> Result<TelemetryDoc> {
    let mut doc = TelemetryDoc::new("MAVLink Waypoints");
    let mut saw_header = false;

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with("QGC WPL") {
            saw_header = true;
            doc.metadata.insert("qgc.version".to_owned(), line.to_owned());
            continue;
        }
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 11 {
            continue;
        }
        let Ok(seq) = cols[0].parse::<u32>() else {
            continue;
        };
        let frame_type = cols[2].parse::<u8>().unwrap_or(3);
        let command = cols[3].parse::<u16>().unwrap_or(16);
        let p2 = cols[5].parse::<f64>().unwrap_or(0.0);
        let lat = cols[8].parse::<f64>().unwrap_or(0.0);
        let lon = cols[9].parse::<f64>().unwrap_or(0.0);
        let alt = cols[10].parse::<f64>().unwrap_or(0.0);
        let p_lat = decimal_places(cols[8]);
        let p_lon = decimal_places(cols[9]);
        if doc.gps_points.len() < MAX_TELEM_ITEMS {
            doc.gps_points.push(GpsPoint {
                seq,
                timestamp_sec: f64::from(seq),
                lat: if lat.is_finite() { lat } else { 0.0 },
                lon: if lon.is_finite() { lon } else { 0.0 },
                alt_m: if alt.is_finite() { alt } else { 0.0 },
                speed_mps: if (command == 178 || p2 > 0.0) && p2.is_finite() { p2 } else { 0.0 },
                command,
                frame_type,
                sentence_type: format!("MAV_CMD_{command}"),
                checksum_ok: lat.is_finite() && lon.is_finite() && (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon),
                precision_decimals: p_lat.max(p_lon),
            });
        }
    }

    if !saw_header && doc.gps_points.is_empty() {
        return Err(Error::codec("waypoints", "missing 'QGC WPL 110' header or MAVLink waypoint rows"));
    }
    Ok(doc)
}

// ---------------------------------------------------------------------------
// 10 Structural Automotive, Robotics & IoT Operations
// ---------------------------------------------------------------------------

fn apply_filter_ids(
    doc: &mut TelemetryDoc,
    can_ids: &[String],
    topics: &[String],
    query: Option<&str>,
) -> usize {
    let id_set: BTreeSet<String> = can_ids.iter().map(|s| normalize_can_id(s)).collect();
    let topic_needles: Vec<String> = topics.iter().map(|s| s.to_ascii_lowercase()).collect();
    let q = query.map(str::to_ascii_lowercase).filter(|s| !s.is_empty());

    let mut kept = 0usize;

    if !doc.frames.is_empty() {
        doc.frames.retain(|f| {
            if !id_set.is_empty() && !id_set.contains(&normalize_can_id(&f.id)) {
                return false;
            }
            if !topic_needles.is_empty()
                && !topic_needles
                    .iter()
                    .any(|t| f.channel.to_ascii_lowercase().contains(t) || f.id.to_ascii_lowercase().contains(t))
            {
                return false;
            }
            if let Some(needle) = &q
                && !f.id.to_ascii_lowercase().contains(needle)
                && !f.channel.to_ascii_lowercase().contains(needle)
                && !f.tags.values().any(|v| v.to_ascii_lowercase().contains(needle))
            {
                return false;
            }
            true
        });
        kept += doc.frames.len();
    }
    if !doc.signals.is_empty() {
        doc.signals.retain(|s| {
            if !id_set.is_empty() && !id_set.contains(&format!("0x{:03X}", s.msg_id)) {
                return false;
            }
            if !topic_needles.is_empty()
                && !topic_needles
                    .iter()
                    .any(|t| s.name.to_ascii_lowercase().contains(t) || s.receivers.to_ascii_lowercase().contains(t))
            {
                return false;
            }
            if let Some(needle) = &q
                && !s.name.to_ascii_lowercase().contains(needle)
                && !s.unit.to_ascii_lowercase().contains(needle)
                && !format!("0x{:03x}", s.msg_id).contains(needle)
            {
                return false;
            }
            true
        });
        kept = kept.max(doc.signals.len());
    }
    if !doc.gps_points.is_empty() && (!topic_needles.is_empty() || q.is_some()) {
        doc.gps_points.retain(|p| {
            if !topic_needles.is_empty()
                && !topic_needles
                    .iter()
                    .any(|t| p.sentence_type.to_ascii_lowercase().contains(t))
            {
                return false;
            }
            if let Some(needle) = &q
                && !p.sentence_type.to_ascii_lowercase().contains(needle)
            {
                return false;
            }
            true
        });
        kept = kept.max(doc.gps_points.len());
    }
    if !doc.links.is_empty() {
        if let Some(needle) = &q {
            doc.links.retain(|l| l.name.to_ascii_lowercase().contains(needle));
            doc.joints.retain(|j| {
                j.name.to_ascii_lowercase().contains(needle)
                    || j.parent.to_ascii_lowercase().contains(needle)
                    || j.child.to_ascii_lowercase().contains(needle)
            });
        }
        kept = kept.max(doc.links.len());
    }
    // Keep doc.channels synchronized with surviving frames/signals
    if !doc.channels.is_empty() && (!id_set.is_empty() || !topic_needles.is_empty() || q.is_some()) {
        let active_channels: BTreeSet<String> = doc
            .frames
            .iter()
            .flat_map(|f| [f.channel.to_ascii_lowercase(), f.id.to_ascii_lowercase()])
            .chain(doc.signals.iter().map(|s| format!("0x{:03x}", s.msg_id)))
            .collect();
        doc.channels.retain(|_, (topic, _)| {
            let tl = topic.to_ascii_lowercase();
            active_channels.iter().any(|ac| !ac.is_empty() && (tl == *ac || tl.starts_with(ac)))
        });
    }
    kept
}

fn apply_resample(doc: &mut TelemetryDoc, target_hz: f64) -> usize {
    let hz = target_hz.clamp(0.1, 1000.0);
    let min_dt = 1.0 / hz;
    if doc.frames.len() >= 2 {
        doc.frames.sort_by(|a, b| a.timestamp_sec.total_cmp(&b.timestamp_sec));
        let mut kept = Vec::with_capacity(doc.frames.len());
        let mut last_ts = f64::NEG_INFINITY;
        for f in &doc.frames {
            if kept.is_empty() || (f.timestamp_sec - last_ts) >= min_dt - 1e-9 {
                last_ts = f.timestamp_sec;
                kept.push(f.clone());
            }
        }
        doc.frames = kept;
        return doc.frames.len();
    }
    if doc.gps_points.len() >= 2 {
        doc.gps_points.sort_by(|a, b| a.timestamp_sec.total_cmp(&b.timestamp_sec));
        let mut kept = Vec::with_capacity(doc.gps_points.len());
        let mut last_ts = f64::NEG_INFINITY;
        for pt in &doc.gps_points {
            if kept.is_empty() || (pt.timestamp_sec - last_ts) >= min_dt - 1e-9 {
                last_ts = pt.timestamp_sec;
                kept.push(pt.clone());
            }
        }
        doc.gps_points = kept;
        return doc.gps_points.len();
    }
    0
}

fn apply_rebase_time(doc: &mut TelemetryDoc, start_sec: f64) -> usize {
    let target_start = if start_sec.is_finite() { start_sec } else { 0.0 };
    if !doc.frames.is_empty() {
        let min_ts = doc
            .frames
            .iter()
            .map(|f| f.timestamp_sec)
            .fold(f64::INFINITY, f64::min);
        if min_ts.is_finite() {
            for f in &mut doc.frames {
                f.timestamp_sec = round6(f.timestamp_sec - min_ts + target_start);
            }
        }
        return doc.frames.len();
    }
    if !doc.gps_points.is_empty() {
        let min_ts = doc
            .gps_points
            .iter()
            .map(|p| p.timestamp_sec)
            .fold(f64::INFINITY, f64::min);
        if min_ts.is_finite() {
            for p in &mut doc.gps_points {
                p.timestamp_sec = round6(p.timestamp_sec - min_ts + target_start);
            }
        }
        return doc.gps_points.len();
    }
    0
}

fn apply_anonymize_gps(
    doc: &mut TelemetryDoc,
    precision_decimals: u8,
    shift_lat: f64,
    shift_lon: f64,
) -> usize {
    let dp = precision_decimals.min(6);
    let factor = 10_f64.powi(i32::from(dp));
    let dlat = if shift_lat.is_finite() { shift_lat } else { 0.0 };
    let dlon = if shift_lon.is_finite() { shift_lon } else { 0.0 };
    for pt in &mut doc.gps_points {
        pt.lat = (((pt.lat + dlat).clamp(-90.0, 90.0)) * factor).round() / factor;
        pt.lon = (((pt.lon + dlon).clamp(-180.0, 180.0)) * factor).round() / factor;
        pt.precision_decimals = dp;
    }
    doc.gps_points.len()
}

fn apply_clamp_limits(
    doc: &mut TelemetryDoc,
    max_altitude_m: Option<f64>,
    max_speed_mps: Option<f64>,
    max_effort: Option<f64>,
) -> usize {
    let mut clamped = 0usize;
    if let Some(max_alt) = max_altitude_m.filter(|v| v.is_finite() && *v > 0.0) {
        for pt in &mut doc.gps_points {
            if pt.alt_m > max_alt {
                pt.alt_m = round3(max_alt);
                clamped += 1;
            }
        }
    }
    if let Some(max_spd) = max_speed_mps.filter(|v| v.is_finite() && *v > 0.0) {
        for pt in &mut doc.gps_points {
            if pt.speed_mps > max_spd {
                pt.speed_mps = round3(max_spd);
                clamped += 1;
            }
        }
        for j in &mut doc.joints {
            if let Some(v) = j.velocity
                && v > max_spd
            {
                j.velocity = Some(round3(max_spd));
                clamped += 1;
            }
        }
    }
    if let Some(max_eff) = max_effort.filter(|v| v.is_finite() && *v > 0.0) {
        for j in &mut doc.joints {
            if let Some(eff) = j.effort
                && eff > max_eff
            {
                j.effort = Some(round3(max_eff));
                clamped += 1;
            }
        }
    }
    clamped
}

fn apply_strip_errors(doc: &mut TelemetryDoc) -> usize {
    let before_f = doc.frames.len();
    doc.frames.retain(|f| !f.is_error);
    let before_g = doc.gps_points.len();
    doc.gps_points.retain(|p| p.checksum_ok);
    before_f.saturating_sub(doc.frames.len()) + before_g.saturating_sub(doc.gps_points.len())
}

fn apply_normalize_units(doc: &mut TelemetryDoc) -> usize {
    let mut changed = 0usize;
    for sig in &mut doc.signals {
        match sig.unit.to_ascii_lowercase().as_str() {
            "mph" => {
                sig.scale = round6(sig.scale * 0.447_04);
                sig.min = round3(sig.min * 0.447_04);
                sig.max = round3(sig.max * 0.447_04);
                "m/s".clone_into(&mut sig.unit);
                changed += 1;
            }
            "km/h" | "kph" => {
                sig.scale = round6(sig.scale / 3.6);
                sig.min = round3(sig.min / 3.6);
                sig.max = round3(sig.max / 3.6);
                "m/s".clone_into(&mut sig.unit);
                changed += 1;
            }
            "kn" | "knots" => {
                sig.scale = round6(sig.scale * 0.514_444);
                sig.min = round3(sig.min * 0.514_444);
                sig.max = round3(sig.max * 0.514_444);
                "m/s".clone_into(&mut sig.unit);
                changed += 1;
            }
            "ft" | "feet" => {
                sig.scale = round6(sig.scale * 0.3048);
                sig.min = round3(sig.min * 0.3048);
                sig.max = round3(sig.max * 0.3048);
                "m".clone_into(&mut sig.unit);
                changed += 1;
            }
            "degf" | "f" | "°f" => {
                sig.scale = round6(sig.scale * (5.0 / 9.0));
                sig.offset = round3((sig.offset - 32.0) * (5.0 / 9.0));
                sig.min = round3((sig.min - 32.0) * (5.0 / 9.0));
                sig.max = round3((sig.max - 32.0) * (5.0 / 9.0));
                "C".clone_into(&mut sig.unit);
                changed += 1;
            }
            _ => {}
        }
    }
    for f in &mut doc.frames {
        match f.unit.to_ascii_lowercase().as_str() {
            "mph" => {
                for v in f.fields.values_mut() {
                    *v = round3(*v * 0.447_04);
                }
                "m/s".clone_into(&mut f.unit);
                f.tags.insert("unit".to_owned(), "m/s".to_owned());
                changed += 1;
            }
            "km/h" | "kph" => {
                for v in f.fields.values_mut() {
                    *v = round3(*v / 3.6);
                }
                "m/s".clone_into(&mut f.unit);
                f.tags.insert("unit".to_owned(), "m/s".to_owned());
                changed += 1;
            }
            "kn" | "knots" => {
                for v in f.fields.values_mut() {
                    *v = round3(*v * 0.514_444);
                }
                "m/s".clone_into(&mut f.unit);
                f.tags.insert("unit".to_owned(), "m/s".to_owned());
                changed += 1;
            }
            "ft" | "feet" => {
                for v in f.fields.values_mut() {
                    *v = round3(*v * 0.3048);
                }
                "m".clone_into(&mut f.unit);
                f.tags.insert("unit".to_owned(), "m".to_owned());
                changed += 1;
            }
            "degf" | "f" | "°f" => {
                for v in f.fields.values_mut() {
                    *v = round3((*v - 32.0) * (5.0 / 9.0));
                }
                "C".clone_into(&mut f.unit);
                f.tags.insert("unit".to_owned(), "C".to_owned());
                changed += 1;
            }
            _ => {}
        }
    }
    changed
}

fn apply_audit_robot(doc: &mut TelemetryDoc) -> usize {
    let mut fixed = 0usize;
    let mut known_links: BTreeSet<String> = doc.links.iter().map(|l| l.name.clone()).collect();
    for l in &mut doc.links {
        if l.mass_kg.is_none_or(|m| m <= 0.0 || !m.is_finite()) {
            l.mass_kg = Some(0.1);
            fixed += 1;
        }
    }
    for j in &mut doc.joints {
        let needs_limits = j.joint_type.eq_ignore_ascii_case("revolute")
            || j.joint_type.eq_ignore_ascii_case("prismatic");
        if needs_limits {
            if j.lower.is_none() || j.upper.is_none() || j.lower > j.upper {
                j.lower = Some(-std::f64::consts::PI);
                j.upper = Some(std::f64::consts::PI);
                fixed += 1;
            }
            if j.effort.is_none_or(|e| e <= 0.0) {
                j.effort = Some(50.0);
                fixed += 1;
            }
            if j.velocity.is_none_or(|v| v <= 0.0) {
                j.velocity = Some(2.0);
                fixed += 1;
            }
        }
        // Synthesize missing referenced parent/child links so kinematic tree is watertight
        for link_ref in [&j.parent, &j.child] {
            if !link_ref.is_empty()
                && !known_links.contains(link_ref)
                && doc.links.len() < MAX_TELEM_ITEMS
            {
                known_links.insert(link_ref.clone());
                doc.links.push(RobotLink {
                    name: link_ref.clone(),
                    mass_kg: Some(0.1),
                    visual_geom: "box".to_owned(),
                });
                fixed += 1;
            }
        }
    }
    fixed
}

fn apply_strip_metadata(doc: &mut TelemetryDoc) -> usize {
    let removed = doc.comments.len() + doc.metadata.len();
    doc.comments.clear();
    doc.metadata.clear();
    removed
}

fn apply_sort(doc: &mut TelemetryDoc, by: &str, descending: bool) {
    match by.to_ascii_lowercase().as_str() {
        "time" => {
            doc.frames.sort_by(|a, b| a.timestamp_sec.total_cmp(&b.timestamp_sec));
            doc.gps_points.sort_by(|a, b| a.timestamp_sec.total_cmp(&b.timestamp_sec));
        }
        "id" => {
            doc.frames.sort_by_key(|f| f.id.to_ascii_lowercase());
            doc.signals.sort_by_key(|s| s.msg_id);
            doc.gps_points.sort_by_key(|p| p.seq);
        }
        _ => {
            doc.frames.sort_by_key(|f| f.channel.to_ascii_lowercase());
            doc.signals.sort_by_key(|s| s.name.to_ascii_lowercase());
            doc.links.sort_by_key(|l| l.name.to_ascii_lowercase());
            doc.joints.sort_by_key(|j| j.name.to_ascii_lowercase());
        }
    }
    if descending {
        doc.frames.reverse();
        doc.signals.reverse();
        doc.links.reverse();
        doc.joints.reverse();
        doc.gps_points.reverse();
    }
}

// ---------------------------------------------------------------------------
// Inspection & Safety / Error / GPS-PII Audit
// ---------------------------------------------------------------------------

#[expect(clippy::too_many_lines, reason = "aggregates telemetry counts, rates, durations, GPS PII, robot issues, and preview items")]
pub(crate) fn build_telemetry_info(doc: &TelemetryDoc) -> TelemetryInfo {
    let frame_errors = doc.frames.iter().filter(|f| f.is_error).count();
    let gps_errors = doc.gps_points.iter().filter(|p| !p.checksum_ok).count();
    let error_count = frame_errors + gps_errors;
    let gps_pii_count = doc
        .gps_points
        .iter()
        .filter(|p| p.precision_decimals >= 4 && (p.lat.abs() > 1e-6 || p.lon.abs() > 1e-6))
        .count();

    let mut robot_issues = Vec::new();
    let link_names: BTreeSet<&str> = doc.links.iter().map(|l| l.name.as_str()).collect();
    for l in &doc.links {
        if l.mass_kg.is_none_or(|m| m <= 0.0 || !m.is_finite()) && robot_issues.len() < 16 {
            robot_issues.push(format!("link '{}': missing or zero inertial mass", l.name));
        }
    }
    for j in &doc.joints {
        let needs_limits = j.joint_type.eq_ignore_ascii_case("revolute")
            || j.joint_type.eq_ignore_ascii_case("prismatic");
        if needs_limits
            && (j.lower.is_none()
                || j.upper.is_none()
                || j.lower > j.upper
                || j.effort.is_none_or(|e| e <= 0.0)
                || j.velocity.is_none_or(|v| v <= 0.0))
            && robot_issues.len() < 16
        {
            robot_issues.push(format!(
                "joint '{}' ({}): missing or invalid safety <limit>",
                j.name, j.joint_type
            ));
        }
        if !link_names.is_empty() && robot_issues.len() < 16 {
            if !j.parent.is_empty() && !link_names.contains(j.parent.as_str()) {
                robot_issues.push(format!(
                    "joint '{}': references unknown parent link '{}'",
                    j.name, j.parent
                ));
            } else if !j.child.is_empty() && !link_names.contains(j.child.as_str()) {
                robot_issues.push(format!(
                    "joint '{}': references unknown child link '{}'",
                    j.name, j.child
                ));
            } else if !j.parent.is_empty() && j.parent == j.child {
                robot_issues.push(format!(
                    "joint '{}': parent and child link '{}' form a self-loop",
                    j.name, j.parent
                ));
            }
        }
    }

    let timestamps: Vec<f64> = if doc.frames.is_empty() {
        doc.gps_points.iter().map(|p| p.timestamp_sec).collect()
    } else {
        doc.frames.iter().map(|f| f.timestamp_sec).collect()
    };
    let (duration_sec, sample_rate_hz) = if timestamps.len() >= 2 {
        let tmin = timestamps.iter().copied().fold(f64::INFINITY, f64::min);
        let tmax = timestamps.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let dur = (tmax - tmin).max(0.0);
        let hz = if dur > 1e-6 {
            Some(round2(((timestamps.len() - 1) as f64) / dur))
        } else {
            None
        };
        (round3(dur), hz)
    } else {
        (0.0, None)
    };

    let channel_count = if doc.channels.is_empty() {
        let distinct: BTreeSet<&str> = doc
            .frames
            .iter()
            .map(|f| if f.id.is_empty() { f.channel.as_str() } else { f.id.as_str() })
            .collect();
        distinct.len()
    } else {
        doc.channels.len()
    };

    let mut preview_items = Vec::new();
    for s in doc.signals.iter().take(24) {
        preview_items.push(TelemetryItemPreview {
            name: truncate_str(&s.name, 36),
            kind: "signal".to_owned(),
            detail: format!("0x{:03X} {}b scale={} {}", s.msg_id, s.length, s.scale, s.unit),
            value: s.max,
        });
    }
    if preview_items.is_empty() {
        for j in doc.joints.iter().take(24) {
            preview_items.push(TelemetryItemPreview {
                name: truncate_str(&j.name, 36),
                kind: j.joint_type.clone(),
                detail: format!("{} -> {}", j.parent, j.child),
                value: j.effort.unwrap_or(0.0),
            });
        }
    }
    if preview_items.is_empty() {
        for l in doc.links.iter().take(24) {
            preview_items.push(TelemetryItemPreview {
                name: truncate_str(&l.name, 36),
                kind: "link".to_owned(),
                detail: format!("mass={:.2}kg {}", l.mass_kg.unwrap_or(0.0), l.visual_geom),
                value: l.mass_kg.unwrap_or(0.0),
            });
        }
    }
    if preview_items.is_empty() {
        for p in doc.gps_points.iter().take(24) {
            preview_items.push(TelemetryItemPreview {
                name: format!("{} #{}", p.sentence_type, p.seq),
                kind: if p.checksum_ok { "gps".to_owned() } else { "error".to_owned() },
                detail: format!("({:.4}, {:.4}) alt={:.1}m", p.lat, p.lon, p.alt_m),
                value: p.alt_m,
            });
        }
    }
    if preview_items.is_empty() {
        for f in doc.frames.iter().take(24) {
            preview_items.push(TelemetryItemPreview {
                name: truncate_str(if f.id.is_empty() { &f.channel } else { &f.id }, 36),
                kind: if f.is_error { "error".to_owned() } else { "frame".to_owned() },
                detail: format!("t={:.3}s {}", f.timestamp_sec, truncate_str(&f.payload_hex, 16)),
                value: f.timestamp_sec,
            });
        }
    }

    TelemetryInfo {
        telemetry_kind: doc.telemetry_kind.clone(),
        message_count: doc.frames.len() + doc.gps_points.len(),
        signal_count: doc.signals.len(),
        channel_count,
        link_count: doc.links.len(),
        joint_count: doc.joints.len(),
        waypoint_count: doc.gps_points.len(),
        error_count,
        gps_pii_count,
        robot_issues,
        sample_rate_hz,
        duration_sec,
        preview_items,
    }
}

// ---------------------------------------------------------------------------
// Encoders Across All 9 Telemetry Formats + JSON, CSV, Markdown, HTML, SVG, PNG
// ---------------------------------------------------------------------------

fn encode_telemetry(doc: &TelemetryDoc, target: Format) -> Result<Vec<u8>> {
    let info = build_telemetry_info(doc);
    match target {
        Format::Dbc => Ok(encode_dbc(doc)),
        Format::CanAsc => Ok(encode_canasc(doc)),
        Format::Candump => Ok(encode_candump(doc)),
        Format::Mcap => Ok(encode_mcap(doc)),
        Format::Urdf => Ok(encode_urdf(doc)),
        Format::GazeboSdf => Ok(encode_gazebo_sdf(doc)),
        Format::Nmea => Ok(encode_nmea(doc)),
        Format::InfluxLp => Ok(encode_influx_lp(doc)),
        Format::Waypoints => Ok(encode_waypoints(doc)),
        Format::JsonData => Ok(encode_json_report(doc, &info).into_bytes()),
        Format::Csv => Ok(encode_csv_report(doc).into_bytes()),
        Format::Markdown => Ok(encode_markdown_report(doc, &info).into_bytes()),
        Format::Html => Ok(encode_html_report(doc, &info).into_bytes()),
        Format::Svg => Ok(render_telemetry_svg(doc, &info).into_bytes()),
        Format::Png => {
            let svg = render_telemetry_svg(doc, &info);
            let res = crate::engines::svg::process(svg.as_bytes(), Format::Png, &[], None)?;
            Ok(res.0)
        }
        _ => Err(Error::UnsupportedConversion {
            from: doc.telemetry_kind.clone(),
            to: target.to_string(),
        }),
    }
}

fn encode_dbc(doc: &TelemetryDoc) -> Vec<u8> {
    let ver = doc.metadata.get("dbc.version").map_or("1.0", String::as_str);
    let mut out = format!("VERSION \"{ver}\"\n\nNS_ :\n\nBS_:\n\n");
    let nodes = if doc.nodes.is_empty() {
        "ECU_Main Telemetry".to_owned()
    } else {
        doc.nodes.join(" ")
    };
    let _ = writeln!(out, "BU_: {nodes}\n");

    let mut by_msg: BTreeMap<u32, Vec<&CanSignal>> = BTreeMap::new();
    for s in &doc.signals {
        by_msg.entry(s.msg_id).or_default().push(s);
    }
    if by_msg.is_empty() {
        let mut seen = BTreeSet::new();
        for f in &doc.frames {
            let mid = parse_can_id_num(&f.id);
            if seen.insert(mid) {
                let name = sanitize_ident(f.tags.get("msg_name").map_or(f.channel.as_str(), String::as_str));
                let _ = writeln!(out, "BO_ {mid} {name}: 8 ECU_Main");
                let _ = writeln!(out, " SG_ {name}_Raw : 0|16@1+ (1,0) [0|65535] \"{}\" Vector__XXX\n", f.unit);
            }
        }
        if seen.is_empty() {
            out.push_str("BO_ 256 TelemetryFrame: 8 ECU_Main\n SG_ Value : 0|16@1+ (0.1,0) [0|6553.5] \"\" Vector__XXX\n\n");
        }
    } else {
        for (mid, sigs) in by_msg {
            let matching_frame = doc.frames.iter().find(|f| parse_can_id_num(&f.id) == mid);
            let mname = matching_frame
                .and_then(|f| f.tags.get("msg_name"))
                .map_or_else(|| format!("MSG_{mid:X}"), |n| sanitize_ident(n));
            let dlc = matching_frame
                .and_then(|f| f.tags.get("dlc"))
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(8);
            let tx_ecu = matching_frame
                .and_then(|f| f.tags.get("tx_ecu"))
                .map_or("ECU_Main", String::as_str);
            let _ = writeln!(out, "BO_ {mid} {mname}: {dlc} {tx_ecu}");
            for s in sigs {
                let sign = if s.is_signed { '-' } else { '+' };
                let rx = if s.receivers.is_empty() {
                    "Vector__XXX"
                } else {
                    s.receivers.as_str()
                };
                let _ = writeln!(
                    out,
                    " SG_ {} : {}|{}@{}{sign} ({},{}) [{}|{}] \"{}\" {rx}",
                    sanitize_ident(&s.name),
                    s.start_bit,
                    s.length,
                    s.byte_order,
                    s.scale,
                    s.offset,
                    s.min,
                    s.max,
                    s.unit
                );
            }
            out.push('\n');
        }
    }
    for c in &doc.comments {
        let _ = writeln!(out, "CM_ {c};");
    }
    out.into_bytes()
}

fn encode_canasc(doc: &TelemetryDoc) -> Vec<u8> {
    let date = doc
        .metadata
        .get("canasc.date")
        .map_or("Tue Dec 29 12:00:00.000 pm 2026", String::as_str);
    let mut out = format!("date {date}\nbase hex  timestamps absolute\nBegin Triggerblock {date}\n");
    for c in &doc.comments {
        let _ = writeln!(out, "// {c}");
    }
    if doc.frames.is_empty() {
        let _ = writeln!(out, "   0.001000 1  100             Rx   d 8 00 01 02 03 04 05 06 07");
    } else {
        for f in &doc.frames {
            let ch_num = f
                .channel
                .chars()
                .filter(char::is_ascii_digit)
                .collect::<String>()
                .parse::<u32>()
                .unwrap_or(1);
            if f.is_error {
                let _ = writeln!(out, "{:10.6} {ch_num} ErrorFrame", f.timestamp_sec);
                continue;
            }
            let id_clean = f.id.trim_start_matches("0x").trim_start_matches("0X");
            let id_str = if id_clean.is_empty() { "100" } else { id_clean };
            let dir = f.tags.get("dir").map_or("Rx", String::as_str);
            let bytes = hex_to_spaced_bytes(&f.payload_hex);
            let dlc = bytes.len();
            let _ = writeln!(
                out,
                "{:10.6} {ch_num}  {id_str:<15} {dir:<4} d {dlc} {}",
                f.timestamp_sec,
                bytes.join(" ")
            );
        }
    }
    out.push_str("End TriggerBlock\n");
    out.into_bytes()
}

fn encode_candump(doc: &TelemetryDoc) -> Vec<u8> {
    let mut out = String::new();
    for c in &doc.comments {
        let _ = writeln!(out, "# {c}");
    }
    if doc.frames.is_empty() {
        out.push_str("(0.001000) can0 100#0001020304050607\n");
    } else {
        for f in &doc.frames {
            let iface = if f.channel.is_empty() { "can0" } else { f.channel.as_str() };
            let id_hex = if f.is_error {
                "20000004".to_owned()
            } else {
                let num = parse_can_id_num(&f.id);
                format!("{num:03X}")
            };
            let payload = if f.payload_hex.is_empty() {
                "00000000".to_owned()
            } else {
                f.payload_hex.clone()
            };
            let _ = writeln!(out, "({:.6}) {iface} {id_hex}#{payload}", f.timestamp_sec);
        }
    }
    out.into_bytes()
}

fn push_mcap_record(out: &mut Vec<u8>, opcode: u8, payload: &[u8]) {
    out.push(opcode);
    out.extend_from_slice(&(payload.len() as u64).to_le_bytes());
    out.extend_from_slice(payload);
}

fn push_mcap_string(buf: &mut Vec<u8>, s: &str) {
    let b = s.as_bytes();
    buf.extend_from_slice(&(b.len() as u32).to_le_bytes());
    buf.extend_from_slice(b);
}

#[expect(clippy::too_many_lines, reason = "encodes MCAP header, schema, channels, CAN/telemetry or GNSS message records, and footer")]
fn encode_mcap(doc: &TelemetryDoc) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(MCAP_MAGIC);

    // 1. Header record (0x01)
    let mut hdr = Vec::new();
    push_mcap_string(
        &mut hdr,
        doc.metadata.get("mcap.profile").map_or("ros2", String::as_str),
    );
    push_mcap_string(&mut hdr, "export2-telemetry");
    push_mcap_record(&mut out, 0x01, &hdr);

    // 2. Schema record (0x03)
    let mut sch = Vec::new();
    sch.extend_from_slice(&1u16.to_le_bytes());
    push_mcap_string(&mut sch, "export2/TelemetryMsg");
    push_mcap_string(&mut sch, "jsonschema");
    push_mcap_string(&mut sch, "{}");
    push_mcap_record(&mut out, 0x03, &sch);

    // 3. Channel records (0x04)
    let mut topic_to_id: BTreeMap<String, u16> = BTreeMap::new();
    for (&cid, (topic, enc)) in &doc.channels {
        let mut ch = Vec::new();
        ch.extend_from_slice(&cid.to_le_bytes());
        ch.extend_from_slice(&1u16.to_le_bytes());
        push_mcap_string(&mut ch, topic);
        push_mcap_string(&mut ch, enc);
        ch.extend_from_slice(&0u32.to_le_bytes()); // metadata map len
        push_mcap_record(&mut out, 0x04, &ch);
        topic_to_id.insert(topic.clone(), cid);
    }
    if topic_to_id.is_empty() {
        let mut next_id = 1u16;
        for f in &doc.frames {
            let topic = if f.channel.is_empty() {
                format!("/can/{}", f.id)
            } else {
                f.channel.clone()
            };
            if let std::collections::btree_map::Entry::Vacant(e) = topic_to_id.entry(topic.clone()) {
                let mut ch = Vec::new();
                ch.extend_from_slice(&next_id.to_le_bytes());
                ch.extend_from_slice(&1u16.to_le_bytes());
                push_mcap_string(&mut ch, &topic);
                push_mcap_string(&mut ch, "json");
                ch.extend_from_slice(&0u32.to_le_bytes());
                push_mcap_record(&mut out, 0x04, &ch);
                e.insert(next_id);
                next_id = next_id.saturating_add(1);
            }
        }
    }
    if topic_to_id.is_empty() {
        let default_topic = if doc.gps_points.is_empty() {
            "/telemetry"
        } else {
            "/gnss/fix"
        };
        let mut ch = Vec::new();
        ch.extend_from_slice(&1u16.to_le_bytes());
        ch.extend_from_slice(&1u16.to_le_bytes());
        push_mcap_string(&mut ch, default_topic);
        push_mcap_string(&mut ch, "json");
        ch.extend_from_slice(&0u32.to_le_bytes());
        push_mcap_record(&mut out, 0x04, &ch);
        topic_to_id.insert(default_topic.to_owned(), 1);
    }

    // 4. Message records (0x05)
    if !doc.frames.is_empty() {
        for (idx, f) in doc.frames.iter().enumerate() {
            let topic = if f.channel.is_empty() {
                format!("/can/{}", f.id)
            } else {
                f.channel.clone()
            };
            let cid = topic_to_id.get(&topic).copied().unwrap_or(1);
            let log_ns = (f.timestamp_sec.max(0.0) * 1_000_000_000.0).round() as u64;
            let payload = serde_json::to_vec(&json!({
                "id": f.id,
                "hex": f.payload_hex,
                "fields": f.fields,
                "error": f.is_error,
            }))
            .unwrap_or_default();
            let mut msg = Vec::with_capacity(22 + payload.len());
            msg.extend_from_slice(&cid.to_le_bytes());
            msg.extend_from_slice(&((idx + 1) as u32).to_le_bytes());
            msg.extend_from_slice(&log_ns.to_le_bytes());
            msg.extend_from_slice(&log_ns.to_le_bytes());
            msg.extend_from_slice(&payload);
            push_mcap_record(&mut out, 0x05, &msg);
        }
    } else if !doc.gps_points.is_empty() {
        let cid = topic_to_id.get("/gnss/fix").copied().unwrap_or(1);
        for (idx, pt) in doc.gps_points.iter().enumerate() {
            let log_ns = (pt.timestamp_sec.max(0.0) * 1_000_000_000.0).round() as u64;
            let payload = serde_json::to_vec(&json!({
                "id": pt.sentence_type,
                "lat": pt.lat,
                "lon": pt.lon,
                "alt_m": pt.alt_m,
                "speed_mps": pt.speed_mps,
                "checksum_ok": pt.checksum_ok,
                "precision_decimals": pt.precision_decimals,
                "error": !pt.checksum_ok,
            }))
            .unwrap_or_default();
            let mut msg = Vec::with_capacity(22 + payload.len());
            msg.extend_from_slice(&cid.to_le_bytes());
            msg.extend_from_slice(&((idx + 1) as u32).to_le_bytes());
            msg.extend_from_slice(&log_ns.to_le_bytes());
            msg.extend_from_slice(&log_ns.to_le_bytes());
            msg.extend_from_slice(&payload);
            push_mcap_record(&mut out, 0x05, &msg);
        }
    }

    // 5. Footer record (0x02) + trailing magic
    let mut footer = Vec::with_capacity(20);
    footer.extend_from_slice(&0u64.to_le_bytes()); // summary_start
    footer.extend_from_slice(&0u64.to_le_bytes()); // summary_offset_start
    footer.extend_from_slice(&0u32.to_le_bytes()); // summary_crc
    push_mcap_record(&mut out, 0x02, &footer);
    out.extend_from_slice(MCAP_MAGIC);
    out
}

fn encode_urdf(doc: &TelemetryDoc) -> Vec<u8> {
    let rname = if doc.name.is_empty() { "export2_robot" } else { doc.name.as_str() };
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<robot name=\"{}\">\n",
        xml_escape(rname)
    );
    for c in &doc.comments {
        let _ = writeln!(out, "  <!-- {} -->", c.replace("--", "- -"));
    }
    let links: Vec<RobotLink> = if doc.links.is_empty() {
        vec![RobotLink {
            name: "base_link".to_owned(),
            mass_kg: Some(1.0),
            visual_geom: "box".to_owned(),
        }]
    } else {
        doc.links.clone()
    };
    for l in &links {
        let _ = writeln!(out, "  <link name=\"{}\">", xml_escape(&l.name));
        if let Some(m) = l.mass_kg {
            let _ = writeln!(out, "    <inertial><mass value=\"{m:.3}\"/></inertial>");
        }
        if !l.visual_geom.is_empty() {
            let geom_tag = match l.visual_geom.to_ascii_lowercase().as_str() {
                "cylinder" => "<cylinder radius=\"0.08\" length=\"0.25\"/>".to_owned(),
                "sphere" => "<sphere radius=\"0.1\"/>".to_owned(),
                "mesh" => format!("<mesh filename=\"package://robot/meshes/{}.stl\"/>", sanitize_slug(&l.name)),
                _ => "<box size=\"0.2 0.2 0.2\"/>".to_owned(),
            };
            let _ = writeln!(out, "    <visual><geometry>{geom_tag}</geometry></visual>");
        }
        out.push_str("  </link>\n");
    }
    for j in &doc.joints {
        let _ = writeln!(
            out,
            "  <joint name=\"{}\" type=\"{}\">",
            xml_escape(&j.name),
            xml_escape(&j.joint_type)
        );
        let _ = writeln!(out, "    <parent link=\"{}\"/>", xml_escape(&j.parent));
        let _ = writeln!(out, "    <child link=\"{}\"/>", xml_escape(&j.child));
        let _ = writeln!(
            out,
            "    <origin xyz=\"{:.3} {:.3} {:.3}\" rpy=\"0 0 0\"/>",
            j.origin_xyz[0], j.origin_xyz[1], j.origin_xyz[2]
        );
        if j.lower.is_some() || j.upper.is_some() || j.effort.is_some() || j.velocity.is_some() {
            out.push_str("    <limit");
            if let Some(lo) = j.lower {
                let _ = write!(out, " lower=\"{lo:.3}\"");
            }
            if let Some(hi) = j.upper {
                let _ = write!(out, " upper=\"{hi:.3}\"");
            }
            if let Some(eff) = j.effort {
                let _ = write!(out, " effort=\"{eff:.2}\"");
            }
            if let Some(vel) = j.velocity {
                let _ = write!(out, " velocity=\"{vel:.2}\"");
            }
            out.push_str("/>\n");
        }
        out.push_str("  </joint>\n");
    }
    out.push_str("</robot>\n");
    out.into_bytes()
}

fn encode_gazebo_sdf(doc: &TelemetryDoc) -> Vec<u8> {
    let ver = doc.metadata.get("sdf.version").map_or("1.9", String::as_str);
    let mname = if doc.name.is_empty() { "export2_model" } else { doc.name.as_str() };
    let grav = doc.metadata.get("sdf.gravity").map_or("0 0 -9.81", String::as_str);
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<sdf version=\"{}\">\n",
        xml_escape(ver),
    );
    for c in &doc.comments {
        let _ = writeln!(out, "  <!-- {} -->", c.replace("--", "- -"));
    }
    let _ = writeln!(
        out,
        "  <world name=\"default\">\n    <gravity>{}</gravity>\n    <model name=\"{}\">",
        xml_escape(grav),
        xml_escape(mname)
    );
    let links: Vec<RobotLink> = if doc.links.is_empty() {
        vec![RobotLink {
            name: "chassis".to_owned(),
            mass_kg: Some(2.0),
            visual_geom: "box".to_owned(),
        }]
    } else {
        doc.links.clone()
    };
    for (idx, l) in links.iter().enumerate() {
        let _ = writeln!(out, "      <link name=\"{}\">", xml_escape(&l.name));
        if let Some(m) = l.mass_kg {
            let _ = writeln!(out, "        <inertial><mass>{m:.3}</mass></inertial>");
        }
        if !l.visual_geom.is_empty() {
            let geom_tag = match l.visual_geom.to_ascii_lowercase().as_str() {
                "cylinder" => "<cylinder><radius>0.08</radius><length>0.25</length></cylinder>".to_owned(),
                "sphere" => "<sphere><radius>0.1</radius></sphere>".to_owned(),
                "mesh" => format!("<mesh><uri>model://{}/meshes/{}.stl</uri></mesh>", sanitize_slug(mname), sanitize_slug(&l.name)),
                _ => "<box><size>0.2 0.2 0.2</size></box>".to_owned(),
            };
            let _ = writeln!(out, "        <visual name=\"visual\"><geometry>{geom_tag}</geometry></visual>");
        }
        if idx == 0 {
            for sname in &doc.nodes {
                let _ = writeln!(out, "        <sensor name=\"{}\" type=\"imu\"/>", xml_escape(sname));
            }
        }
        out.push_str("      </link>\n");
    }
    for j in &doc.joints {
        let _ = writeln!(
            out,
            "      <joint name=\"{}\" type=\"{}\">",
            xml_escape(&j.name),
            xml_escape(&j.joint_type)
        );
        let _ = writeln!(out, "        <parent>{}</parent>", xml_escape(&j.parent));
        let _ = writeln!(out, "        <child>{}</child>", xml_escape(&j.child));
        let _ = writeln!(
            out,
            "        <pose>{:.3} {:.3} {:.3} 0 0 0</pose>",
            j.origin_xyz[0], j.origin_xyz[1], j.origin_xyz[2]
        );
        if j.lower.is_some() || j.upper.is_some() || j.effort.is_some() || j.velocity.is_some() {
            out.push_str("        <axis><limit>");
            if let Some(lo) = j.lower {
                let _ = write!(out, "<lower>{lo:.3}</lower>");
            }
            if let Some(hi) = j.upper {
                let _ = write!(out, "<upper>{hi:.3}</upper>");
            }
            if let Some(eff) = j.effort {
                let _ = write!(out, "<effort>{eff:.2}</effort>");
            }
            if let Some(vel) = j.velocity {
                let _ = write!(out, "<velocity>{vel:.2}</velocity>");
            }
            out.push_str("</limit></axis>\n");
        }
        out.push_str("      </joint>\n");
    }
    out.push_str("    </model>\n  </world>\n</sdf>\n");
    out.into_bytes()
}

fn format_nmea_sentence(body: &str) -> String {
    let cs = body.bytes().fold(0u8, |acc, b| acc ^ b);
    format!("${body}*{cs:02X}\r\n")
}

fn decimal_to_nmea_lat(lat: f64, dp: u8) -> (String, char) {
    let hemi = if lat < 0.0 { 'S' } else { 'N' };
    let abs = lat.abs().min(90.0);
    let mut deg = abs.floor() as u32;
    let frac = usize::from(dp.saturating_sub(1).min(4));
    let scale = 10_f64.powi(frac as i32);
    let mut min = (((abs - f64::from(deg)) * 60.0) * scale).round() / scale;
    if min >= 60.0 {
        min = 0.0;
        deg = (deg + 1).min(90);
    }
    let min_str = format!("{min:0width$.prec$}", width = if frac == 0 { 2 } else { 3 + frac }, prec = frac);
    (format!("{deg:02}{min_str}"), hemi)
}

fn decimal_to_nmea_lon(lon: f64, dp: u8) -> (String, char) {
    let hemi = if lon < 0.0 { 'W' } else { 'E' };
    let abs = lon.abs().min(180.0);
    let mut deg = abs.floor() as u32;
    let frac = usize::from(dp.saturating_sub(1).min(4));
    let scale = 10_f64.powi(frac as i32);
    let mut min = (((abs - f64::from(deg)) * 60.0) * scale).round() / scale;
    if min >= 60.0 {
        min = 0.0;
        deg = (deg + 1).min(180);
    }
    let min_str = format!("{min:0width$.prec$}", width = if frac == 0 { 2 } else { 3 + frac }, prec = frac);
    (format!("{deg:03}{min_str}"), hemi)
}

fn encode_nmea(doc: &TelemetryDoc) -> Vec<u8> {
    let mut out = String::new();
    let pts: Vec<GpsPoint> = if doc.gps_points.is_empty() {
        vec![GpsPoint {
            seq: 0,
            timestamp_sec: 43_200.0,
            lat: 37.77,
            lon: -122.42,
            alt_m: 15.0,
            speed_mps: 0.0,
            command: 16,
            frame_type: 3,
            sentence_type: "GPGGA".to_owned(),
            checksum_ok: true,
            precision_decimals: 2,
        }]
    } else {
        doc.gps_points.clone()
    };
    for pt in &pts {
        let secs = pt.timestamp_sec.rem_euclid(86_400.0);
        let hh = (secs / 3600.0).floor() as u32;
        let mm = ((secs % 3600.0) / 60.0).floor() as u32;
        let ss = secs % 60.0;
        let (lat_s, ns) = decimal_to_nmea_lat(pt.lat, pt.precision_decimals.max(1));
        let (lon_s, ew) = decimal_to_nmea_lon(pt.lon, pt.precision_decimals.max(1));
        if pt.sentence_type.ends_with("RMC") || (pt.speed_mps > 0.0 && pt.alt_m.abs() < 1e-6) {
            let speed_kn = pt.speed_mps / 0.514_444;
            let body = format!(
                "GPRMC,{hh:02}{mm:02}{ss:05.2},A,{lat_s},{ns},{lon_s},{ew},{speed_kn:.2},0.0,291226,,,"
            );
            out.push_str(&format_nmea_sentence(&body));
        } else {
            let body = format!(
                "GPGGA,{hh:02}{mm:02}{ss:05.2},{lat_s},{ns},{lon_s},{ew},1,08,0.9,{:.1},M,0.0,M,,",
                pt.alt_m
            );
            out.push_str(&format_nmea_sentence(&body));
        }
    }
    out.into_bytes()
}

fn encode_influx_lp(doc: &TelemetryDoc) -> Vec<u8> {
    let mut out = String::new();
    for c in &doc.comments {
        let _ = writeln!(out, "# {c}");
    }
    if !doc.frames.is_empty() {
        for f in &doc.frames {
            let meas = sanitize_ident(if f.channel.is_empty() { "telemetry" } else { &f.channel });
            let mut tag_part = String::new();
            for (k, v) in &f.tags {
                let _ = write!(tag_part, ",{}={}", sanitize_ident(k), sanitize_ident(v));
            }
            if !f.id.is_empty() && !f.tags.contains_key("id") {
                let _ = write!(tag_part, ",id={}", sanitize_ident(&f.id));
            }
            if !f.unit.is_empty() && !f.tags.contains_key("unit") {
                let _ = write!(tag_part, ",unit={}", sanitize_ident(&f.unit));
            }
            let fields_part = if f.fields.is_empty() {
                "value=1".to_owned()
            } else {
                f.fields
                    .iter()
                    .map(|(k, v)| format!("{}={v}", sanitize_ident(k)))
                    .collect::<Vec<_>>()
                    .join(",")
            };
            let ts_ns = (f.timestamp_sec.max(0.0) * 1_000_000_000.0).round() as i64;
            let _ = writeln!(out, "{meas}{tag_part} {fields_part} {ts_ns}");
        }
    } else if !doc.gps_points.is_empty() {
        for pt in &doc.gps_points {
            let ts_ns = (pt.timestamp_sec.max(0.0) * 1_000_000_000.0).round() as i64;
            let _ = writeln!(
                out,
                "gnss,seq={} lat={:.6},lon={:.6},alt_m={:.2},speed_mps={:.2} {ts_ns}",
                pt.seq, pt.lat, pt.lon, pt.alt_m, pt.speed_mps
            );
        }
    } else {
        out.push_str("telemetry,source=export2 status=1i 1700000000000000000\n");
    }
    out.into_bytes()
}

fn encode_waypoints(doc: &TelemetryDoc) -> Vec<u8> {
    let mut out = String::from("QGC WPL 110\n");
    let pts: Vec<GpsPoint> = if doc.gps_points.is_empty() {
        vec![GpsPoint {
            seq: 0,
            timestamp_sec: 0.0,
            lat: 37.77,
            lon: -122.42,
            alt_m: 30.0,
            speed_mps: 5.0,
            command: 16,
            frame_type: 3,
            sentence_type: "MAV_CMD_16".to_owned(),
            checksum_ok: true,
            precision_decimals: 2,
        }]
    } else {
        doc.gps_points.clone()
    };
    for (idx, pt) in pts.iter().enumerate() {
        let cur = u8::from(idx == 0);
        let dp = usize::from(pt.precision_decimals.min(7));
        let _ = writeln!(
            out,
            "{idx}\t{cur}\t{}\t{}\t0.000\t{:.2}\t0.000\t0.000\t{:.prec$}\t{:.prec$}\t{:.2}\t1",
            pt.frame_type,
            pt.command,
            pt.speed_mps,
            pt.lat,
            pt.lon,
            pt.alt_m,
            prec = dp
        );
    }
    out.into_bytes()
}

fn encode_json_report(doc: &TelemetryDoc, info: &TelemetryInfo) -> String {
    let payload = json!({
        "summary": info,
        "name": doc.name,
        "nodes": doc.nodes,
        "metadata": doc.metadata,
        "signals": doc.signals.iter().take(128).map(|s| json!({
            "name": s.name,
            "msg_id": format!("0x{:03X}", s.msg_id),
            "start_bit": s.start_bit,
            "length": s.length,
            "scale": s.scale,
            "offset": s.offset,
            "unit": s.unit,
        })).collect::<Vec<_>>(),
        "links": doc.links.iter().map(|l| json!({
            "name": l.name,
            "mass_kg": l.mass_kg,
            "visual_geom": l.visual_geom,
        })).collect::<Vec<_>>(),
        "joints": doc.joints.iter().map(|j| json!({
            "name": j.name,
            "type": j.joint_type,
            "parent": j.parent,
            "child": j.child,
            "lower": j.lower,
            "upper": j.upper,
            "effort": j.effort,
            "velocity": j.velocity,
        })).collect::<Vec<_>>(),
        "gps_points": doc.gps_points.iter().take(128).map(|p| json!({
            "seq": p.seq,
            "lat": p.lat,
            "lon": p.lon,
            "alt_m": p.alt_m,
            "speed_mps": p.speed_mps,
            "checksum_ok": p.checksum_ok,
        })).collect::<Vec<_>>(),
    });
    serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".to_owned())
}

fn encode_csv_report(doc: &TelemetryDoc) -> String {
    if !doc.signals.is_empty() {
        let mut out = String::from("signal,msg_id,start_bit,length,scale,offset,min,max,unit\n");
        for s in &doc.signals {
            let _ = writeln!(
                out,
                "{},0x{:03X},{},{},{},{},{},{},{}",
                csv_cell(&s.name),
                s.msg_id,
                s.start_bit,
                s.length,
                s.scale,
                s.offset,
                s.min,
                s.max,
                csv_cell(&s.unit)
            );
        }
        return out;
    }
    if !doc.gps_points.is_empty() {
        let mut out = String::from("seq,timestamp_sec,lat,lon,alt_m,speed_mps,checksum_ok\n");
        for p in &doc.gps_points {
            let _ = writeln!(
                out,
                "{},{:.3},{:.6},{:.6},{:.2},{:.2},{}",
                p.seq, p.timestamp_sec, p.lat, p.lon, p.alt_m, p.speed_mps, p.checksum_ok
            );
        }
        return out;
    }
    if !doc.links.is_empty() {
        let mut out = String::from("link,mass_kg,geometry\n");
        for l in &doc.links {
            let _ = writeln!(
                out,
                "{},{:.3},{}",
                csv_cell(&l.name),
                l.mass_kg.unwrap_or(0.0),
                csv_cell(&l.visual_geom)
            );
        }
        return out;
    }
    let mut out = String::from("timestamp_sec,channel,id,payload_hex,is_error\n");
    for f in &doc.frames {
        let _ = writeln!(
            out,
            "{:.6},{},{},{},{}",
            f.timestamp_sec,
            csv_cell(&f.channel),
            csv_cell(&f.id),
            csv_cell(&f.payload_hex),
            f.is_error
        );
    }
    out
}

fn encode_markdown_report(doc: &TelemetryDoc, info: &TelemetryInfo) -> String {
    let mut out = format!("# {} Telemetry Report\n\n", info.telemetry_kind);
    let _ = writeln!(
        out,
        "- **Messages / Signals / Channels:** {} / {} / {}\n- **Robot Links / Joints:** {} / {}\n- **Waypoints / GPS PII:** {} / {}\n- **Error Frames / Bad Checksums:** {}\n- **Duration / Rate:** {:.2}s / {}\n",
        info.message_count,
        info.signal_count,
        info.channel_count,
        info.link_count,
        info.joint_count,
        info.waypoint_count,
        info.gps_pii_count,
        info.error_count,
        info.duration_sec,
        info.sample_rate_hz.map_or_else(|| "-".to_owned(), |hz| format!("{hz:.1} Hz"))
    );
    if !doc.signals.is_empty() {
        out.push_str("\n## CAN Signals\n| Signal | Msg ID | Bits | Scale | Unit |\n|---|---:|---:|---:|---|\n");
        for s in doc.signals.iter().take(32) {
            let _ = writeln!(
                out,
                "| {} | 0x{:03X} | {} | {} | {} |",
                s.name, s.msg_id, s.length, s.scale, s.unit
            );
        }
    }
    if !doc.links.is_empty() || !doc.joints.is_empty() {
        out.push_str("\n## Robot Kinematics\n| Joint | Type | Parent | Child | Effort | Velocity |\n|---|---|---|---|---:|---:|\n");
        for j in doc.joints.iter().take(32) {
            let _ = writeln!(
                out,
                "| {} | {} | {} | {} | {} | {} |",
                j.name,
                j.joint_type,
                j.parent,
                j.child,
                j.effort.map_or_else(|| "-".to_owned(), |v| format!("{v:.1}")),
                j.velocity.map_or_else(|| "-".to_owned(), |v| format!("{v:.2}"))
            );
        }
    }
    if !doc.gps_points.is_empty() {
        out.push_str("\n## GNSS / Waypoints\n| Seq | Type | Lat | Lon | Alt (m) | Speed (m/s) | Valid |\n|---:|---|---:|---:|---:|---:|---|\n");
        for p in doc.gps_points.iter().take(32) {
            let _ = writeln!(
                out,
                "| {} | {} | {:.5} | {:.5} | {:.1} | {:.2} | {} |",
                p.seq,
                p.sentence_type,
                p.lat,
                p.lon,
                p.alt_m,
                p.speed_mps,
                if p.checksum_ok { "ok" } else { "err" }
            );
        }
    }
    out
}

fn encode_html_report(doc: &TelemetryDoc, info: &TelemetryInfo) -> String {
    let svg = render_telemetry_svg(doc, info);
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{}</title><style>body{{font-family:system-ui,sans-serif;background:#0f172a;color:#e2e8f0;margin:24px}}</style></head><body><h1>{} Report</h1>{svg}</body></html>",
        xml_escape(&info.telemetry_kind),
        xml_escape(&info.telemetry_kind)
    )
}

/// Renders a dark-slate telemetry/robotics dashboard (`#telem-chart`, `#telem-stage-panel`, `#telem-audit-panel`, `#telem-signal-bar`).
#[expect(
    clippy::too_many_lines,
    reason = "renders CAN signal histogram, URDF/SDF kinematic tree, GNSS/MAVLink trajectory, and telemetry safety audit sidebar"
)]
pub(crate) fn render_telemetry_svg(doc: &TelemetryDoc, info: &TelemetryInfo) -> String {
    let mut svg = String::from(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 960 560\" width=\"960\" height=\"560\" id=\"telem-chart\">\n  <rect width=\"960\" height=\"560\" rx=\"14\" fill=\"#0f172a\"/>\n",
    );
    let _ = writeln!(
        svg,
        "  <text x=\"28\" y=\"38\" fill=\"#f8fafc\" font-family=\"system-ui,sans-serif\" font-size=\"20\" font-weight=\"700\">{} Inspector</text>",
        xml_escape(&info.telemetry_kind)
    );
    let _ = writeln!(
        svg,
        "  <text x=\"28\" y=\"60\" fill=\"#94a3b8\" font-family=\"ui-monospace,monospace\" font-size=\"12\">{} msgs | {} signals | {} channels | {} links / {} joints | {} errors | {} gps pii</text>",
        info.message_count,
        info.signal_count,
        info.channel_count,
        info.link_count,
        info.joint_count,
        info.error_count,
        info.gps_pii_count
    );

    // Left stage viewport (#telem-stage-panel)
    svg.push_str("  <g id=\"telem-stage-panel\">\n");
    svg.push_str("    <rect x=\"28\" y=\"84\" width=\"600\" height=\"444\" rx=\"10\" fill=\"#1e293b\"/>\n");

    if !doc.links.is_empty() || !doc.joints.is_empty() {
        svg.push_str("    <text x=\"46\" y=\"112\" fill=\"#f8fafc\" font-family=\"system-ui,sans-serif\" font-size=\"14\" font-weight=\"600\">Robot Kinematic Tree &amp; Joint Safety</text>\n");
        let n_links = doc.links.len().min(8);
        let mut centers: BTreeMap<&str, (f64, f64)> = BTreeMap::new();
        for (idx, l) in doc.links.iter().take(n_links).enumerate() {
            let col = idx % 2;
            let row = idx / 2;
            let x = 52.0 + (col as f64) * 284.0;
            let y = 136.0 + (row as f64) * 86.0;
            centers.insert(l.name.as_str(), (x + 124.0, y + 30.0));
        }
        for j in &doc.joints {
            if let (Some(&(x1, y1)), Some(&(x2, y2))) = (
                centers.get(j.parent.as_str()),
                centers.get(j.child.as_str()),
            ) {
                let mx = f64::midpoint(x1, x2);
                let my = f64::midpoint(y1, y2) - 14.0;
                let bad = (j.joint_type.eq_ignore_ascii_case("revolute")
                    || j.joint_type.eq_ignore_ascii_case("prismatic"))
                    && (j.lower.is_none()
                        || j.upper.is_none()
                        || j.lower > j.upper
                        || j.effort.is_none_or(|e| e <= 0.0)
                        || j.velocity.is_none_or(|v| v <= 0.0));
                let stroke = if bad { "#f87171" } else { "#38bdf8" };
                let _ = writeln!(
                    svg,
                    "    <path d=\"M {x1:.1} {y1:.1} Q {mx:.1} {my:.1} {x2:.1} {y2:.1}\" fill=\"none\" stroke=\"{stroke}\" stroke-width=\"1.8\"/>"
                );
            }
        }
        for (idx, l) in doc.links.iter().take(n_links).enumerate() {
            let col = idx % 2;
            let row = idx / 2;
            let x = 52.0 + (col as f64) * 284.0;
            let y = 136.0 + (row as f64) * 86.0;
            let bad_mass = l.mass_kg.is_none_or(|m| m <= 0.0);
            let stroke = if bad_mass { "#f87171" } else { "#34d399" };
            let _ = writeln!(
                svg,
                "    <rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"248\" height=\"60\" rx=\"8\" fill=\"#0f172a\" stroke=\"{stroke}\" stroke-width=\"1.3\"/>"
            );
            let _ = writeln!(
                svg,
                "    <text x=\"{:.1}\" y=\"{:.1}\" fill=\"#f8fafc\" font-family=\"ui-monospace,monospace\" font-size=\"12\" font-weight=\"600\">{}</text>",
                x + 12.0,
                y + 24.0,
                xml_escape(&truncate_str(&l.name, 24))
            );
            let mass_str = l
                .mass_kg
                .map_or_else(|| "NO MASS".to_owned(), |m| format!("{m:.2} kg"));
            let _ = writeln!(
                svg,
                "    <text x=\"{:.1}\" y=\"{:.1}\" fill=\"#94a3b8\" font-family=\"ui-monospace,monospace\" font-size=\"10\">mass: {mass_str} | {}</text>",
                x + 12.0,
                y + 44.0,
                xml_escape(if l.visual_geom.is_empty() { "inertial" } else { &l.visual_geom })
            );
        }
        if doc.links.len() > n_links {
            let extra = doc.links.len() - n_links;
            let _ = writeln!(
                svg,
                "    <text x=\"52\" y=\"508\" fill=\"#94a3b8\" font-family=\"ui-monospace,monospace\" font-size=\"10\">+{extra} additional robot links not shown</text>"
            );
        }
    } else if !doc.gps_points.is_empty() {
        svg.push_str("    <text x=\"46\" y=\"112\" fill=\"#f8fafc\" font-family=\"system-ui,sans-serif\" font-size=\"14\" font-weight=\"600\">GNSS Trajectory &amp; Altitude Profile</text>\n");
        let min_lat = doc.gps_points.iter().map(|p| p.lat).fold(f64::INFINITY, f64::min);
        let max_lat = doc.gps_points.iter().map(|p| p.lat).fold(f64::NEG_INFINITY, f64::max);
        let min_lon = doc.gps_points.iter().map(|p| p.lon).fold(f64::INFINITY, f64::min);
        let max_lon = doc.gps_points.iter().map(|p| p.lon).fold(f64::NEG_INFINITY, f64::max);
        let span_lat = (max_lat - min_lat).max(1e-4);
        let span_lon = (max_lon - min_lon).max(1e-4);

        svg.push_str("    <rect x=\"48\" y=\"128\" width=\"560\" height=\"246\" rx=\"8\" fill=\"#0f172a\" stroke=\"#334155\"/>\n");
        let mut path_d = String::new();
        for (idx, pt) in doc.gps_points.iter().take(256).enumerate() {
            let px = 76.0 + ((pt.lon - min_lon) / span_lon) * 504.0;
            let py = 348.0 - ((pt.lat - min_lat) / span_lat) * 196.0;
            if idx == 0 {
                let _ = write!(path_d, "M {px:.1} {py:.1}");
            } else {
                let _ = write!(path_d, " L {px:.1} {py:.1}");
            }
        }
        if !path_d.is_empty() {
            let _ = writeln!(
                svg,
                "    <path d=\"{path_d}\" fill=\"none\" stroke=\"#38bdf8\" stroke-width=\"2.2\"/>"
            );
        }
        for pt in doc.gps_points.iter().take(48) {
            let px = 76.0 + ((pt.lon - min_lon) / span_lon) * 504.0;
            let py = 348.0 - ((pt.lat - min_lat) / span_lat) * 196.0;
            let fill = if pt.checksum_ok { "#34d399" } else { "#f87171" };
            let _ = writeln!(
                svg,
                "    <circle cx=\"{px:.1}\" cy=\"{py:.1}\" r=\"4\" fill=\"{fill}\" stroke=\"#0f172a\"/>"
            );
        }
        // Altitude bars (#telem-signal-bar)
        svg.push_str("    <g id=\"telem-signal-bar\">\n");
        let max_alt = doc.gps_points.iter().map(|p| p.alt_m.abs()).fold(1.0_f64, f64::max);
        let n_alt = doc.gps_points.len().min(20);
        let bw = (552.0 / (n_alt.max(1) as f64) - 4.0).clamp(8.0, 44.0);
        for (i, pt) in doc.gps_points.iter().take(n_alt).enumerate() {
            let bx = 50.0 + (i as f64) * (bw + 4.0);
            let bh = (pt.alt_m.max(0.0) / max_alt * 92.0).max(6.0);
            let by = 502.0 - bh;
            let _ = writeln!(
                svg,
                "      <rect x=\"{bx:.1}\" y=\"{by:.1}\" width=\"{bw:.1}\" height=\"{bh:.1}\" rx=\"3\" fill=\"#a78bfa\" fill-opacity=\"0.85\"/>"
            );
        }
        svg.push_str("    </g>\n");
    } else if !doc.signals.is_empty() {
        svg.push_str("    <text x=\"46\" y=\"112\" fill=\"#f8fafc\" font-family=\"system-ui,sans-serif\" font-size=\"14\" font-weight=\"600\">CAN Bus Signal Bit-Layout &amp; Ranges</text>\n");
        svg.push_str("    <g id=\"telem-signal-bar\">\n");
        for (idx, s) in doc.signals.iter().take(9).enumerate() {
            let y = 134.0 + (idx as f64) * 40.0;
            let _ = writeln!(
                svg,
                "      <rect x=\"46\" y=\"{y:.1}\" width=\"562\" height=\"30\" rx=\"6\" fill=\"#0f172a\" stroke=\"#334155\"/>"
            );
            let bar_x = 230.0 + f64::from(s.start_bit.min(63)) * 5.2;
            let bar_w = (f64::from(s.length.clamp(1, 64)) * 5.2).min((600.0 - bar_x).max(4.0));
            let _ = writeln!(
                svg,
                "      <rect x=\"{bar_x:.1}\" y=\"{:.1}\" width=\"{bar_w:.1}\" height=\"14\" rx=\"3\" fill=\"#38bdf8\" fill-opacity=\"0.8\"/>",
                y + 8.0
            );
            let _ = writeln!(
                svg,
                "      <text x=\"58\" y=\"{:.1}\" fill=\"#e2e8f0\" font-family=\"ui-monospace,monospace\" font-size=\"10\">0x{:03X} {} ({})</text>",
                y + 19.0,
                s.msg_id,
                xml_escape(&truncate_str(&s.name, 14)),
                xml_escape(&truncate_str(&s.unit, 6))
            );
        }
        svg.push_str("    </g>\n");
    } else {
        svg.push_str("    <text x=\"46\" y=\"112\" fill=\"#f8fafc\" font-family=\"system-ui,sans-serif\" font-size=\"14\" font-weight=\"600\">Telemetry Bus Traffic &amp; Channel Histogram</text>\n");
        let mut counts: BTreeMap<String, (usize, bool)> = BTreeMap::new();
        for f in &doc.frames {
            let key = if f.id.is_empty() { f.channel.clone() } else { f.id.clone() };
            let entry = counts.entry(key).or_insert((0, false));
            entry.0 += 1;
            entry.1 |= f.is_error;
        }
        let max_cnt = counts.values().map(|(c, _)| *c).max().unwrap_or(1) as f64;
        svg.push_str("    <g id=\"telem-signal-bar\">\n");
        for (idx, (key, (cnt, has_err))) in counts.into_iter().take(10).enumerate() {
            let y = 136.0 + (idx as f64) * 36.0;
            let bw = ((cnt as f64) / max_cnt * 340.0).max(16.0);
            let col = if has_err { "#f87171" } else { "#38bdf8" };
            let _ = writeln!(
                svg,
                "      <text x=\"48\" y=\"{:.1}\" fill=\"#cbd5e1\" font-family=\"ui-monospace,monospace\" font-size=\"11\">{}</text>",
                y + 16.0,
                xml_escape(&truncate_str(&key, 18))
            );
            let _ = writeln!(
                svg,
                "      <rect x=\"210\" y=\"{:.1}\" width=\"{bw:.1}\" height=\"18\" rx=\"4\" fill=\"{col}\" fill-opacity=\"0.85\"/>",
                y + 4.0
            );
            let _ = writeln!(
                svg,
                "      <text x=\"{:.1}\" y=\"{:.1}\" fill=\"#94a3b8\" font-family=\"ui-monospace,monospace\" font-size=\"10\">{cnt}</text>",
                218.0 + bw,
                y + 16.0
            );
        }
        svg.push_str("    </g>\n");
    }
    svg.push_str("  </g>\n");

    // Right sidebar: Telemetry Safety Audit (#telem-audit-panel)
    svg.push_str("  <g id=\"telem-audit-panel\">\n");
    svg.push_str("    <rect x=\"648\" y=\"84\" width=\"284\" height=\"444\" rx=\"10\" fill=\"#1e293b\"/>\n");
    svg.push_str("    <text x=\"668\" y=\"114\" fill=\"#f8fafc\" font-family=\"system-ui,sans-serif\" font-size=\"14\" font-weight=\"600\">Telemetry Safety Audit</text>\n");
    let total_issues = info.error_count + info.gps_pii_count + info.robot_issues.len();
    let rows = [
        ("Format", info.telemetry_kind.clone()),
        ("Messages", info.message_count.to_string()),
        ("CAN Signals", info.signal_count.to_string()),
        ("Channels", info.channel_count.to_string()),
        ("Robot Links", info.link_count.to_string()),
        ("Robot Joints", info.joint_count.to_string()),
        ("Waypoints", info.waypoint_count.to_string()),
        ("Duration", format!("{:.2}s", info.duration_sec)),
        (
            "Sample Rate",
            info.sample_rate_hz
                .map_or_else(|| "-".to_owned(), |hz| format!("{hz:.1} Hz")),
        ),
        ("Bus Errors", info.error_count.to_string()),
        ("GPS PII", info.gps_pii_count.to_string()),
        (
            "Audit Status",
            if total_issues == 0 {
                "SAFE READY".to_owned()
            } else {
                format!("{total_issues} WARN")
            },
        ),
    ];
    for (idx, (k, v)) in rows.iter().enumerate() {
        let y = 148.0 + (idx as f64) * 30.0;
        let _ = writeln!(
            svg,
            "    <text x=\"668\" y=\"{y:.1}\" fill=\"#94a3b8\" font-family=\"system-ui,sans-serif\" font-size=\"11\">{k}</text>"
        );
        let val_fill = if *k == "Audit Status" {
            if total_issues == 0 { "#34d399" } else { "#f87171" }
        } else {
            "#f8fafc"
        };
        let _ = writeln!(
            svg,
            "    <text x=\"914\" y=\"{y:.1}\" fill=\"{val_fill}\" font-family=\"ui-monospace,monospace\" font-size=\"11\" font-weight=\"{}\" text-anchor=\"end\">{}</text>",
            if *k == "Audit Status" { "700" } else { "400" },
            xml_escape(&truncate_str(v, 18))
        );
    }
    svg.push_str("  </g>\n");
    svg.push_str("</svg>\n");
    svg
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn normalize_can_id(raw: &str) -> String {
    normalize_can_id_radix(raw, false)
}

fn normalize_can_id_radix(raw: &str, prefer_dec: bool) -> String {
    let trimmed = raw.trim();
    let has_hex_prefix = trimmed.starts_with("0x") || trimmed.starts_with("0X");
    let clean = trimmed
        .trim_end_matches('x')
        .trim_end_matches('X')
        .trim_start_matches("0x")
        .trim_start_matches("0X");
    if prefer_dec && !has_hex_prefix {
        if let Ok(n) = clean.parse::<u32>() {
            return format!("0x{n:03X}");
        }
    }
    if let Ok(n) = u32::from_str_radix(clean, 16) {
        format!("0x{n:03X}")
    } else if let Ok(n) = clean.parse::<u32>() {
        format!("0x{n:03X}")
    } else {
        trimmed.to_owned()
    }
}

fn parse_can_id_num(raw: &str) -> u32 {
    let clean = raw
        .trim()
        .trim_end_matches('x')
        .trim_end_matches('X')
        .trim_start_matches("0x")
        .trim_start_matches("0X");
    u32::from_str_radix(clean, 16).unwrap_or(0x100)
}

fn hex_to_spaced_bytes(hex: &str) -> Vec<String> {
    let clean: String = hex.chars().filter(char::is_ascii_hexdigit).collect();
    if clean.len() < 2 {
        return vec!["00".to_owned()];
    }
    clean
        .as_bytes()
        .chunks(2)
        .filter(|c| c.len() == 2)
        .take(64)
        .map(|c| String::from_utf8_lossy(c).to_ascii_uppercase())
        .collect()
}

fn decimal_places(s: &str) -> u8 {
    s.trim()
        .split_once('.')
        .map_or(0, |(_, f)| f.trim_end_matches('0').len().min(12) as u8)
}

fn collect_xml_attrs(e: &quick_xml::events::BytesStart<'_>) -> BTreeMap<String, String> {
    let mut attrs = BTreeMap::new();
    for a in e.attributes().flatten() {
        let k = String::from_utf8_lossy(a.key.as_ref()).into_owned();
        let v = String::from_utf8_lossy(&a.value).into_owned();
        attrs.insert(k, v);
    }
    attrs
}

fn sanitize_slug(s: &str) -> String {
    let mut out = String::new();
    let mut prev_us = false;
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_us = false;
        } else if !prev_us && !out.is_empty() {
            out.push('_');
            prev_us = true;
        }
    }
    let res: String = out.trim_matches('_').chars().take(40).collect();
    if res.is_empty() { "item".to_owned() } else { res }
}

fn sanitize_ident(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() { "metric".to_owned() } else { out }
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn round6(v: f64) -> f64 {
    (v * 1_000_000.0).round() / 1_000_000.0
}

fn csv_cell(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_owned()
    }
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    let mut out: String = s.chars().take(max_chars).collect();
    if s.chars().count() > max_chars {
        out.push_str("...");
    }
    out
}
