//! Pure-Rust networking, packet captures, flows, DNS & proxy config engine (`#![forbid(unsafe_code)]`).
//!
//! Supports 9 networking formats (`MediaKind::Network`) with zero new dependencies:
//! - **PCAP** (`.pcap`): Classic libpcap binary packet captures (Ethernet + IPv4 + TCP/UDP/ICMP)
//! - **PCAPNG** (`.pcapng`): Next-Generation PCAPNG binary packet captures (SHB/IDB/EPB)
//! - **DNS Zone** (`.zone`): BIND / RFC 1035 DNS Zone files (`$ORIGIN`, `$TTL`, `SOA`, `A`, `AAAA`, `MX`, `TXT`, ...)
//! - **Hosts** (`.hosts`): `/etc/hosts` IP-to-hostname mapping tables
//! - **`NetFlow`** (`.netflow`): `NetFlow` / IPFIX JSON or CSV flow records
//! - **Zeek** (`.zeek`): Zeek/Bro TSV network connection logs (`#separator`, `#fields`)
//! - **iptables** (`.iptables`): Linux `iptables-save` firewall rulesets
//! - **`HAProxy`** (`.haproxy`): `HAProxy` frontend/backend load-balancer configurations
//! - **Nginx** (`.nginx`): Nginx server/upstream/location reverse-proxy configurations

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use crate::bundle::BundleEntry;
use crate::diff::NetworkDiff;
use crate::error::{Error, Result};
use crate::format::{Format, MediaKind};
use crate::inspect::{AssetInspection, NetworkInfo, NetworkRecordPreview};
use crate::recipe::Operation;

const MAX_NET_RECORDS: usize = 16_384;

#[derive(Debug, Clone, Default)]
pub(crate) struct NetworkRecord {
    pub(crate) timestamp_ms: Option<i64>,
    pub(crate) timestamp_str: Option<String>,
    pub(crate) protocol: String,
    pub(crate) src: String,
    pub(crate) dst: Option<String>,
    pub(crate) src_port: Option<u16>,
    pub(crate) dst_port: Option<u16>,
    pub(crate) bytes: Option<u64>,
    pub(crate) packets: Option<u64>,
    pub(crate) action: Option<String>,
    pub(crate) ttl: Option<u32>,
    pub(crate) summary: String,
    pub(crate) raw_frame: Option<Vec<u8>>,
    pub(crate) attrs: Vec<(String, String)>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct NetworkDoc {
    pub(crate) net_kind: String,
    pub(crate) title: Option<String>,
    pub(crate) origin: Option<String>,
    pub(crate) records: Vec<NetworkRecord>,
}

// ---------------------------------------------------------------------------
// Public entrypoints
// ---------------------------------------------------------------------------

pub(crate) fn inspect(format: Format, bytes: &[u8]) -> Result<AssetInspection> {
    let doc = parse_network(format, bytes)?;
    let info = build_network_info(&doc);
    Ok(AssetInspection {
        format,
        kind: MediaKind::Network,
        byte_size: bytes.len(),
        width: Some(960),
        height: Some(560),
        layers: Vec::new(),
        colors: Vec::new(),
        animation: None,
        scene3d: None,
        video: None,
        subtitle: None,
        photo: None,
        document: None,
        data: None,
        localization: None,
        geo: None,
        bio: None,
        cad: None,
        music: None,
        archive: None,
        web: None,
        log: None,
        security: None,
        network: Some(info),
        devops: None,
        finance: None,
        academic: None,
        ml: None,
        med: None,
        game: None,
        telemetry: None,
        export_targets: format.export_targets().to_vec(),
    })
}

pub(crate) fn process(
    format: Format,
    bytes: &[u8],
    ops: &[Operation],
    target: Format,
) -> Result<(Vec<u8>, Vec<String>)> {
    let mut doc = parse_network(format, bytes)?;
    let mut applied = Vec::new();

    for op in ops {
        match op {
            Operation::NetFilter {
                protocol,
                port,
                ip_or_host,
                action,
            } => {
                let before = doc.records.len();
                apply_filter(
                    &mut doc,
                    protocol.as_deref(),
                    *port,
                    ip_or_host.as_deref(),
                    action.as_deref(),
                );
                applied.push(format!(
                    "net-filter ({before} -> {} records)",
                    doc.records.len()
                ));
            }
            Operation::NetAnonymizeIp { ipv4_prefix_bits } => {
                let prefix = match ipv4_prefix_bits {
                    8 => 8,
                    16 => 16,
                    _ => 24,
                };
                let masked = apply_anonymize_ip(&mut doc, prefix);
                applied.push(format!("net-anonymize-ip (/{prefix}, {masked} IPs masked)"));
            }
            Operation::NetDedupe => {
                let before = doc.records.len();
                apply_dedupe(&mut doc);
                applied.push(format!(
                    "net-dedupe ({before} -> {} records)",
                    doc.records.len()
                ));
            }
            Operation::NetSort { by, descending } => {
                apply_sort(&mut doc, by, *descending);
                applied.push(format!(
                    "net-sort ({by}, {})",
                    if *descending { "desc" } else { "asc" }
                ));
            }
            Operation::NetStripPayload => {
                let stripped = apply_strip_payload(&mut doc);
                applied.push(format!(
                    "net-strip-payload ({stripped} frames/fields scrubbed)"
                ));
            }
            Operation::NetLimit { limit } => {
                let before = doc.records.len();
                doc.records.truncate((*limit).max(1));
                applied.push(format!(
                    "net-limit ({before} -> {} records)",
                    doc.records.len()
                ));
            }
            Operation::NetFilterBpf { expr } => {
                let before = doc.records.len();
                apply_filter_bpf(&mut doc, expr);
                applied.push(format!(
                    "net-filter-bpf (`{expr}`, {before} -> {} records)",
                    doc.records.len()
                ));
            }
            Operation::NetExtractDns => {
                let before = doc.records.len();
                let extracted = apply_extract_dns(&mut doc);
                applied.push(format!(
                    "net-extract-dns ({before} -> {extracted} DNS records)"
                ));
            }
            _ => {}
        }
    }

    let out = encode_network(&doc, target)?;
    Ok((out, applied))
}

/// Merges multiple packet captures, flow logs, DNS zones, hosts tables, or proxy/firewall configs.
pub fn merge_network(inputs: &[(&str, &[u8])], target: Format) -> Result<Vec<u8>> {
    if inputs.is_empty() {
        return Err(Error::codec("network", "merge_network requires at least one input"));
    }
    let mut merged = NetworkDoc {
        net_kind: net_kind_for_format(target).to_owned(),
        title: Some("Merged Network Dataset".to_owned()),
        origin: None,
        records: Vec::new(),
    };
    for (name, bytes) in inputs {
        let fmt = Format::detect(Some(std::path::Path::new(name)), bytes)?;
        let doc = parse_network(fmt, bytes)?;
        if merged.origin.is_none() {
            merged.origin = doc.origin;
        }
        for rec in doc.records {
            if merged.records.len() >= MAX_NET_RECORDS {
                break;
            }
            merged.records.push(rec);
        }
    }
    apply_sort(&mut merged, "timestamp", false);
    encode_network(&merged, target)
}

/// Computes a cross-format structural, volume, endpoint, and security-finding diff between two network files.
pub(crate) fn diff_network(
    before_fmt: Format,
    before_bytes: &[u8],
    after_fmt: Format,
    after_bytes: &[u8],
) -> Option<NetworkDiff> {
    let doc_a = parse_network(before_fmt, before_bytes).ok()?;
    let doc_b = parse_network(after_fmt, after_bytes).ok()?;
    let info_a = build_network_info(&doc_a);
    let info_b = build_network_info(&doc_b);

    let ep_a: BTreeSet<String> = info_a.endpoints.iter().cloned().collect();
    let ep_b: BTreeSet<String> = info_b.endpoints.iter().cloned().collect();
    Some(NetworkDiff {
        record_count_before: info_a.record_count,
        record_count_after: info_b.record_count,
        bytes_delta: (info_b.total_bytes as i64) - (info_a.total_bytes as i64),
        ip_findings_delta: (info_b.ip_findings as i64) - (info_a.ip_findings as i64),
        insecure_delta: (info_b.insecure_findings.len() as i64)
            - (info_a.insecure_findings.len() as i64),
        added_endpoints: ep_b.difference(&ep_a).take(16).cloned().collect(),
        removed_endpoints: ep_a.difference(&ep_b).take(16).cloned().collect(),
    })
}

/// Explodes a network capture, DNS zone, or config by protocol/record type plus a JSON summary.
pub(crate) fn explode_network(
    format: Format,
    bytes: &[u8],
    stem: &str,
) -> Result<Vec<BundleEntry>> {
    let doc = parse_network(format, bytes)?;
    let info = build_network_info(&doc);
    let mut by_proto: BTreeMap<String, Vec<NetworkRecord>> = BTreeMap::new();
    for rec in &doc.records {
        let key = if rec.protocol.is_empty() {
            "other".to_owned()
        } else {
            rec.protocol.to_ascii_lowercase()
        };
        by_proto.entry(key).or_default().push(rec.clone());
    }

    let ext = format.extension();
    let mut entries = Vec::new();
    for (proto, group) in by_proto.into_iter().take(64) {
        let sub_doc = NetworkDoc {
            net_kind: doc.net_kind.clone(),
            title: Some(format!("{} ({})", doc.title.as_deref().unwrap_or("Network"), proto)),
            origin: doc.origin.clone(),
            records: group,
        };
        let encoded = encode_network(&sub_doc, format)?;
        let slug = sanitize_slug(&proto);
        entries.push(BundleEntry {
            path: format!("{stem}/protocols/{slug}.{ext}"),
            bytes: encoded,
            input_bytes: bytes.len(),
            format: format.to_string(),
        });
    }

    let summary_json = encode_json_report(&doc, &info);
    entries.push(BundleEntry {
        path: format!("{stem}/network-summary.json"),
        bytes: summary_json.into_bytes(),
        input_bytes: bytes.len(),
        format: "jsondata".to_owned(),
    });
    Ok(entries)
}

fn net_kind_for_format(format: Format) -> &'static str {
    match format {
        Format::Pcap | Format::Pcapng => "capture",
        Format::DnsZone | Format::Hosts => "dns",
        Format::Iptables => "firewall",
        Format::Haproxy | Format::Nginx => "proxy",
        _ => "flow",
    }
}

// ---------------------------------------------------------------------------
// Parsers across all 9 formats
// ---------------------------------------------------------------------------

fn parse_network(format: Format, bytes: &[u8]) -> Result<NetworkDoc> {
    if bytes.is_empty() {
        return Err(Error::codec(format.extension(), "empty network input"));
    }
    let doc = match format {
        Format::Pcap => parse_pcap(bytes)?,
        Format::Pcapng => parse_pcapng(bytes)?,
        Format::DnsZone => parse_dns_zone(&String::from_utf8_lossy(bytes))?,
        Format::Hosts => parse_hosts(&String::from_utf8_lossy(bytes))?,
        Format::Netflow => parse_netflow(&String::from_utf8_lossy(bytes))?,
        Format::Zeek => parse_zeek(&String::from_utf8_lossy(bytes))?,
        Format::Iptables => parse_iptables(&String::from_utf8_lossy(bytes))?,
        Format::Haproxy => parse_haproxy(&String::from_utf8_lossy(bytes))?,
        Format::Nginx => parse_nginx(&String::from_utf8_lossy(bytes))?,
        _ => {
            return Err(Error::codec(
                "network",
                format!("unsupported network format: {format}"),
            ));
        }
    };
    if doc.records.is_empty() {
        return Err(Error::codec(
            format.extension(),
            "no valid network records parsed from input",
        ));
    }
    Ok(doc)
}

// 1. Classic libpcap binary capture
fn parse_pcap(bytes: &[u8]) -> Result<NetworkDoc> {
    if bytes.len() < 24 {
        return Err(Error::codec("pcap", "truncated PCAP global header (< 24 bytes)"));
    }
    let magic = [bytes[0], bytes[1], bytes[2], bytes[3]];
    let (little_endian, nano) = match magic {
        [0xd4, 0xc3, 0xb2, 0xa1] => (true, false),
        [0x4d, 0x3c, 0xb2, 0xa1] => (true, true),
        [0xa1, 0xb2, 0xc3, 0xd4] => (false, false),
        [0xa1, 0xb2, 0x3c, 0x4d] => (false, true),
        _ => return Err(Error::codec("pcap", "invalid PCAP magic header")),
    };
    let read_u32 = |off: usize| -> Option<u32> {
        let s: [u8; 4] = bytes.get(off..off + 4)?.try_into().ok()?;
        Some(if little_endian {
            u32::from_le_bytes(s)
        } else {
            u32::from_be_bytes(s)
        })
    };

    let mut pos = 24usize;
    let mut records = Vec::new();
    while pos + 16 <= bytes.len() && records.len() < MAX_NET_RECORDS {
        let Some(ts_sec) = read_u32(pos) else { break };
        let Some(ts_sub) = read_u32(pos + 4) else { break };
        let Some(incl_len) = read_u32(pos + 8) else { break };
        let Some(orig_len) = read_u32(pos + 12) else { break };
        pos += 16;
        let len = incl_len as usize;
        if len > 65_535 || pos.checked_add(len).is_none_or(|e| e > bytes.len()) {
            break;
        }
        let frame = &bytes[pos..pos + len];
        pos += len;
        let sub_ms = if nano {
            i64::from(ts_sub) / 1_000_000
        } else {
            i64::from(ts_sub) / 1_000
        };
        let ts_ms = i64::from(ts_sec) * 1000 + sub_ms;
        records.push(decode_ethernet_frame(frame, ts_ms, u64::from(orig_len.max(incl_len))));
    }
    if records.is_empty() {
        return Err(Error::codec("pcap", "no valid packet records found in PCAP"));
    }
    Ok(NetworkDoc {
        net_kind: "capture".to_owned(),
        title: Some("PCAP Packet Capture".to_owned()),
        origin: None,
        records,
    })
}

// 2. PCAPNG binary capture (SHB + IDB + EPB)
fn parse_pcapng(bytes: &[u8]) -> Result<NetworkDoc> {
    if bytes.len() < 28 || bytes[0..4] != [0x0a, 0x0d, 0x0d, 0x0a] {
        return Err(Error::codec("pcapng", "missing PCAPNG Section Header Block magic"));
    }
    let little_endian = bytes.get(8..12) == Some(&[0x4d, 0x3c, 0x2b, 0x1a]);
    let read_u32 = |off: usize| -> Option<u32> {
        let s: [u8; 4] = bytes.get(off..off + 4)?.try_into().ok()?;
        Some(if little_endian {
            u32::from_le_bytes(s)
        } else {
            u32::from_be_bytes(s)
        })
    };

    let mut pos = 0usize;
    let mut records = Vec::new();
    while pos + 12 <= bytes.len() && records.len() < MAX_NET_RECORDS {
        let Some(block_type) = read_u32(pos) else { break };
        let Some(block_len) = read_u32(pos + 4) else { break };
        let blen = block_len as usize;
        if blen < 12 || pos.checked_add(blen).is_none_or(|e| e > bytes.len()) {
            break;
        }
        // Enhanced Packet Block (0x00000006)
        if block_type == 0x0000_0006 && blen >= 32 {
            let ts_hi = u64::from(read_u32(pos + 12).unwrap_or(0));
            let ts_lo = u64::from(read_u32(pos + 16).unwrap_or(0));
            let cap_len = read_u32(pos + 20).unwrap_or(0) as usize;
            let orig_len = u64::from(read_u32(pos + 24).unwrap_or(cap_len as u32));
            let pkt_start = pos + 28;
            if cap_len <= 65_535 && pkt_start + cap_len <= pos + blen - 4 {
                let raw_micros = (ts_hi << 32) | ts_lo;
                let epoch_ms = (raw_micros / 1000) as i64;
                let frame = &bytes[pkt_start..pkt_start + cap_len];
                records.push(decode_ethernet_frame(frame, epoch_ms, orig_len.max(cap_len as u64)));
            }
        }
        pos += blen;
    }
    if records.is_empty() {
        return Err(Error::codec("pcapng", "no Enhanced Packet Blocks found in PCAPNG"));
    }
    Ok(NetworkDoc {
        net_kind: "capture".to_owned(),
        title: Some("PCAPNG Packet Capture".to_owned()),
        origin: None,
        records,
    })
}

fn decode_ethernet_frame(frame: &[u8], ts_ms: i64, orig_len: u64) -> NetworkRecord {
    // Ethernet (14 bytes) + IPv4 (min 20 bytes)
    if frame.len() >= 34 && frame[12] == 0x08 && frame[13] == 0x00 {
        let ihl = usize::from(frame[14] & 0x0f) * 4;
        if ihl >= 20 && 14 + ihl <= frame.len() {
            let proto_num = frame[23];
            let src = format!("{}.{}.{}.{}", frame[26], frame[27], frame[28], frame[29]);
            let dst = format!("{}.{}.{}.{}", frame[30], frame[31], frame[32], frame[33]);
            let l4 = &frame[14 + ihl..];
            return decode_l4_record(proto_num, src, dst, l4, frame, ts_ms, orig_len, "IPv4");
        }
    }
    // Ethernet (14 bytes) + IPv6 (40 bytes fixed header)
    if frame.len() >= 54 && frame[12] == 0x86 && frame[13] == 0xdd {
        let next_hdr = frame[20];
        let src = format_ipv6_bytes(&frame[22..38]);
        let dst = format_ipv6_bytes(&frame[38..54]);
        let l4 = &frame[54..];
        return decode_l4_record(next_hdr, src, dst, l4, frame, ts_ms, orig_len, "IPv6");
    }
    NetworkRecord {
        timestamp_ms: Some(ts_ms),
        timestamp_str: Some(format_epoch_ms_iso(ts_ms)),
        protocol: "ETH".to_owned(),
        src: "ethernet".to_owned(),
        bytes: Some(orig_len),
        packets: Some(1),
        summary: format!("Ethernet frame ({orig_len} B)"),
        raw_frame: Some(frame.to_vec()),
        ..NetworkRecord::default()
    }
}

#[expect(clippy::too_many_arguments, reason = "shared IPv4/IPv6 L4 packet dissector")]
fn decode_l4_record(
    proto_num: u8,
    src: String,
    dst: String,
    l4: &[u8],
    frame: &[u8],
    ts_ms: i64,
    orig_len: u64,
    l3_fallback: &str,
) -> NetworkRecord {
    let mut attrs: Vec<(String, String)> = Vec::new();
    let (mut proto, sport, dport) = match proto_num {
        6 => (
            "TCP".to_owned(),
            l4.get(0..2).map(|b| u16::from_be_bytes([b[0], b[1]])),
            l4.get(2..4).map(|b| u16::from_be_bytes([b[0], b[1]])),
        ),
        17 => (
            "UDP".to_owned(),
            l4.get(0..2).map(|b| u16::from_be_bytes([b[0], b[1]])),
            l4.get(2..4).map(|b| u16::from_be_bytes([b[0], b[1]])),
        ),
        1 => ("ICMP".to_owned(), None, None),
        58 => ("ICMPv6".to_owned(), None, None),
        _ => (l3_fallback.to_owned(), None, None),
    };

    let mut flag_str = String::new();
    if proto_num == 6 && l4.len() >= 14 {
        let f = l4[13];
        let mut flags = Vec::new();
        if f & 0x02 != 0 {
            flags.push("SYN");
        }
        if f & 0x10 != 0 {
            flags.push("ACK");
        }
        if f & 0x01 != 0 {
            flags.push("FIN");
        }
        if f & 0x04 != 0 {
            flags.push("RST");
        }
        if f & 0x08 != 0 {
            flags.push("PSH");
        }
        if !flags.is_empty() {
            flag_str = flags.join(",");
            attrs.push(("tcp_flags".to_owned(), flag_str.clone()));
        }
    }

    let mut dns_summary: Option<String> = None;
    if proto_num == 17
        && (sport == Some(53) || dport == Some(53))
        && l4.len() >= 20
        && let Some((qname, qtype)) = parse_dns_qname_and_type(&l4[8..])
    {
        "DNS".clone_into(&mut proto);
        attrs.push(("dns_query".to_owned(), qname.clone()));
        attrs.push(("dns_qtype".to_owned(), qtype.to_owned()));
        dns_summary = Some(format!("DNS {qtype} {qname} ({src} -> {dst}, {orig_len} B)"));
    }

    let summary = if let Some(ds) = dns_summary {
        ds
    } else {
        match (sport, dport) {
            (Some(sp), Some(dp)) if !flag_str.is_empty() => {
                format!("{proto} {src}:{sp} -> {dst}:{dp} [{flag_str}] ({orig_len} B)")
            }
            (Some(sp), Some(dp)) => format!("{proto} {src}:{sp} -> {dst}:{dp} ({orig_len} B)"),
            _ => format!("{proto} {src} -> {dst} ({orig_len} B)"),
        }
    };

    NetworkRecord {
        timestamp_ms: Some(ts_ms),
        timestamp_str: Some(format_epoch_ms_iso(ts_ms)),
        protocol: proto,
        src,
        dst: Some(dst),
        src_port: sport,
        dst_port: dport,
        bytes: Some(orig_len),
        packets: Some(1),
        summary,
        attrs,
        raw_frame: Some(frame.to_vec()),
        ..NetworkRecord::default()
    }
}

fn format_ipv6_bytes(bytes: &[u8]) -> String {
    if bytes.len() < 16 {
        return "::".to_owned();
    }
    let segs: Vec<String> = bytes[..16]
        .chunks_exact(2)
        .map(|c| format!("{:x}", u16::from_be_bytes([c[0], c[1]])))
        .collect();
    segs.join(":")
}

fn parse_dns_qname_and_type(dns: &[u8]) -> Option<(String, &'static str)> {
    if dns.len() < 17 {
        return None;
    }
    let qdcount = u16::from_be_bytes([dns[4], dns[5]]);
    if qdcount == 0 {
        return None;
    }
    let mut pos = 12usize;
    let mut labels = Vec::new();
    let mut steps = 0usize;
    while pos < dns.len() && steps < 32 {
        steps += 1;
        let len = usize::from(dns[pos]);
        pos += 1;
        if len == 0 {
            break;
        }
        // Reject compression pointers in the question section or out-of-bounds lengths
        if (len & 0xc0) != 0 || pos + len > dns.len() {
            return None;
        }
        let lbl = std::str::from_utf8(&dns[pos..pos + len]).ok()?;
        if !lbl.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')) {
            return None;
        }
        labels.push(lbl);
        pos += len;
    }
    if labels.is_empty() || pos + 4 > dns.len() {
        return None;
    }
    let qtype_num = u16::from_be_bytes([dns[pos], dns[pos + 1]]);
    let qtype = match qtype_num {
        1 => "A",
        2 => "NS",
        5 => "CNAME",
        6 => "SOA",
        12 => "PTR",
        15 => "MX",
        16 => "TXT",
        28 => "AAAA",
        33 => "SRV",
        _ => "ANY",
    };
    Some((labels.join("."), qtype))
}

// 3. BIND / RFC 1035 DNS Zone file
fn parse_dns_zone(text: &str) -> Result<NetworkDoc> {
    let mut origin = "example.com.".to_owned();
    let mut default_ttl: u32 = 3600;
    let mut records = Vec::new();
    let mut last_owner = "@".to_owned();

    for raw_line in text.lines() {
        if records.len() >= MAX_NET_RECORDS {
            break;
        }
        let no_comment = raw_line.split(';').next().unwrap_or("").trim_end();
        let trimmed = no_comment.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("$ORIGIN") {
            let val = rest.trim();
            if !val.is_empty() {
                val.clone_into(&mut origin);
            }
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("$TTL") {
            if let Ok(t) = rest.trim().parse::<u32>() {
                default_ttl = t;
            }
            continue;
        }
        let toks: Vec<&str> = trimmed.split_whitespace().collect();
        if toks.len() < 3 {
            continue;
        }
        let starts_ws = raw_line.starts_with([' ', '\t']);
        let mut idx = 0usize;
        let owner = if starts_ws {
            last_owner.clone()
        } else {
            idx = 1;
            toks[0].to_owned()
        };
        last_owner.clone_from(&owner);

        let mut ttl = default_ttl;
        if let Some(t) = toks.get(idx).and_then(|s| s.parse::<u32>().ok()) {
            ttl = t;
            idx += 1;
        }
        if toks.get(idx).is_some_and(|s| s.eq_ignore_ascii_case("IN")) {
            idx += 1;
        }
        let Some(&rtype_raw) = toks.get(idx) else {
            continue;
        };
        let rtype = rtype_raw.to_ascii_uppercase();
        if !matches!(
            rtype.as_str(),
            "SOA" | "NS" | "A" | "AAAA" | "CNAME" | "MX" | "TXT" | "SRV" | "CAA" | "PTR"
        ) {
            continue;
        }
        let rdata = toks[idx + 1..].join(" ");
        if rdata.is_empty() {
            continue;
        }
        let fqdn = if owner == "@" {
            origin.clone()
        } else if owner.ends_with('.') {
            owner
        } else {
            format!("{owner}.{origin}")
        };
        records.push(NetworkRecord {
            protocol: rtype.clone(),
            src: fqdn.clone(),
            dst: Some(rdata.clone()),
            ttl: Some(ttl),
            summary: format!("{fqdn} {ttl} IN {rtype} {rdata}"),
            ..NetworkRecord::default()
        });
    }
    if records.is_empty() {
        return Err(Error::codec("zone", "no valid BIND DNS zone resource records found"));
    }
    Ok(NetworkDoc {
        net_kind: "dns".to_owned(),
        title: Some(format!("DNS Zone: {origin}")),
        origin: Some(origin),
        records,
    })
}

// 4. /etc/hosts table
fn parse_hosts(text: &str) -> Result<NetworkDoc> {
    let mut records = Vec::new();
    for raw_line in text.lines() {
        if records.len() >= MAX_NET_RECORDS {
            break;
        }
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let toks: Vec<&str> = line.split_whitespace().collect();
        if toks.len() < 2 {
            continue;
        }
        let ip = toks[0];
        if !looks_like_ip(ip) {
            continue;
        }
        let proto = if ip.contains(':') { "AAAA" } else { "A" };
        for &host in &toks[1..] {
            records.push(NetworkRecord {
                protocol: proto.to_owned(),
                src: host.to_owned(),
                dst: Some(ip.to_owned()),
                summary: format!("{ip} -> {host}"),
                ..NetworkRecord::default()
            });
        }
    }
    if records.is_empty() {
        return Err(Error::codec("hosts", "no valid IP hostname mappings found"));
    }
    Ok(NetworkDoc {
        net_kind: "dns".to_owned(),
        title: Some("Hosts Table".to_owned()),
        origin: None,
        records,
    })
}

// 5. NetFlow / IPFIX JSON or CSV
fn parse_netflow(text: &str) -> Result<NetworkDoc> {
    let trimmed = text.trim();
    let mut records = Vec::new();
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        let val: serde_json::Value = serde_json::from_str(trimmed)
            .map_err(|e| Error::codec("netflow", format!("invalid NetFlow JSON: {e}")))?;
        let arr = val
            .get("flows")
            .and_then(serde_json::Value::as_array)
            .or_else(|| val.as_array())
            .ok_or_else(|| Error::codec("netflow", "expected `flows` array or JSON array"))?;
        for f in arr.iter().take(MAX_NET_RECORDS) {
            let Some(obj) = f.as_object() else { continue };
            let src = obj
                .get("src_ip")
                .or_else(|| obj.get("src"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or("0.0.0.0")
                .to_owned();
            let dst = obj
                .get("dst_ip")
                .or_else(|| obj.get("dst"))
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned);
            let proto = obj
                .get("proto")
                .or_else(|| obj.get("protocol"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or("TCP")
                .to_ascii_uppercase();
            let sport = obj
                .get("src_port")
                .and_then(serde_json::Value::as_u64)
                .and_then(|v| u16::try_from(v).ok());
            let dport = obj
                .get("dst_port")
                .and_then(serde_json::Value::as_u64)
                .and_then(|v| u16::try_from(v).ok());
            let bytes_n = obj.get("bytes").and_then(serde_json::Value::as_u64);
            let packets_n = obj.get("packets").and_then(serde_json::Value::as_u64);
            let ts_ms = obj.get("ts_ms").and_then(serde_json::Value::as_i64);
            let dst_s = dst.as_deref().unwrap_or("-");
            let summary = format!(
                "{proto} {src}:{} -> {dst_s}:{} ({} B)",
                sport.unwrap_or(0),
                dport.unwrap_or(0),
                bytes_n.unwrap_or(0)
            );
            records.push(NetworkRecord {
                timestamp_ms: ts_ms,
                timestamp_str: ts_ms.map(format_epoch_ms_iso),
                protocol: proto,
                src,
                dst,
                src_port: sport,
                dst_port: dport,
                bytes: bytes_n,
                packets: packets_n,
                summary,
                ..NetworkRecord::default()
            });
        }
    } else {
        for raw_line in trimmed.lines().skip(1) {
            if records.len() >= MAX_NET_RECORDS {
                break;
            }
            let cols: Vec<&str> = raw_line.split(',').map(str::trim).collect();
            if cols.len() < 6 {
                continue;
            }
            let src = cols[0].to_owned();
            let dst = cols[1].to_owned();
            let sport = cols[2].parse::<u16>().ok();
            let dport = cols[3].parse::<u16>().ok();
            let proto = cols[4].to_ascii_uppercase();
            let bytes_n = cols[5].parse::<u64>().ok();
            let packets_n = cols.get(6).and_then(|s| s.parse::<u64>().ok());
            records.push(NetworkRecord {
                protocol: proto.clone(),
                src: src.clone(),
                dst: Some(dst.clone()),
                src_port: sport,
                dst_port: dport,
                bytes: bytes_n,
                packets: packets_n,
                summary: format!("{proto} {src} -> {dst}:{}", dport.unwrap_or(0)),
                ..NetworkRecord::default()
            });
        }
    }
    if records.is_empty() {
        return Err(Error::codec("netflow", "no valid NetFlow records parsed"));
    }
    Ok(NetworkDoc {
        net_kind: "flow".to_owned(),
        title: Some("NetFlow / IPFIX Records".to_owned()),
        origin: None,
        records,
    })
}

// 6. Zeek / Bro TSV connection log
fn parse_zeek(text: &str) -> Result<NetworkDoc> {
    let mut fields: Vec<String> = Vec::new();
    let mut sep = '\t';
    let mut records = Vec::new();

    for raw_line in text.lines() {
        if records.len() >= MAX_NET_RECORDS {
            break;
        }
        let line = raw_line.trim_end_matches(['\r', '\n']);
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("#separator") {
            let tok = rest.trim();
            if tok == "\\x09" || tok == "\t" {
                sep = '\t';
            } else if tok == "," {
                sep = ',';
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("#fields") {
            fields = rest
                .trim()
                .split(sep)
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .collect();
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = line.split(sep).collect();
        if cols.len() < 4 {
            continue;
        }
        let col_by = |name: &str| -> Option<&str> {
            let idx = fields.iter().position(|f| f == name)?;
            cols.get(idx).copied().filter(|v| *v != "-" && *v != "(empty)")
        };
        let ts_ms = col_by("ts")
            .and_then(|s| s.parse::<f64>().ok())
            .filter(|v| v.is_finite())
            .map(|s| (s * 1000.0).round() as i64);
        let src = col_by("id.orig_h")
            .or_else(|| cols.get(2).copied())
            .unwrap_or("0.0.0.0")
            .to_owned();
        let sport = col_by("id.orig_p").and_then(|s| s.parse::<u16>().ok());
        let dst = col_by("id.resp_h")
            .or_else(|| cols.get(4).copied())
            .map(str::to_owned);
        let dport = col_by("id.resp_p").and_then(|s| s.parse::<u16>().ok());
        let proto = col_by("proto")
            .unwrap_or("tcp")
            .to_ascii_uppercase();
        let orig_b = col_by("orig_bytes").and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
        let resp_b = col_by("resp_bytes").and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
        let total_b = orig_b.saturating_add(resp_b);
        let summary = format!(
            "{proto} {src} -> {}:{} ({total_b} B)",
            dst.as_deref().unwrap_or("-"),
            dport.unwrap_or(0)
        );
        records.push(NetworkRecord {
            timestamp_ms: ts_ms,
            timestamp_str: ts_ms.map(format_epoch_ms_iso),
            protocol: proto,
            src,
            dst,
            src_port: sport,
            dst_port: dport,
            bytes: Some(total_b),
            packets: Some(1),
            summary,
            ..NetworkRecord::default()
        });
    }
    if records.is_empty() {
        return Err(Error::codec("zeek", "no valid Zeek TSV log rows found"));
    }
    Ok(NetworkDoc {
        net_kind: "flow".to_owned(),
        title: Some("Zeek Network Connection Log".to_owned()),
        origin: None,
        records,
    })
}

// 7. Linux iptables-save ruleset
fn parse_iptables(text: &str) -> Result<NetworkDoc> {
    let mut table = "filter".to_owned();
    let mut records = Vec::new();
    for raw_line in text.lines() {
        if records.len() >= MAX_NET_RECORDS {
            break;
        }
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line == "COMMIT" {
            continue;
        }
        if let Some(t) = line.strip_prefix('*') {
            t.trim().clone_into(&mut table);
            continue;
        }
        if !line.starts_with("-A ") && !line.starts_with("-I ") {
            continue;
        }
        let toks: Vec<&str> = line.split_whitespace().collect();
        let chain = toks.get(1).copied().unwrap_or("INPUT").to_owned();
        let flag_val = |flag: &str| -> Option<String> {
            toks.windows(2)
                .find(|w| w[0] == flag)
                .map(|w| w[1].to_owned())
        };
        let proto = flag_val("-p")
            .unwrap_or_else(|| "ALL".to_owned())
            .to_ascii_uppercase();
        let src = flag_val("-s").unwrap_or_else(|| "0.0.0.0/0".to_owned());
        let dst = flag_val("-d");
        let dport = flag_val("--dport").and_then(|s| s.parse::<u16>().ok());
        let action = flag_val("-j").unwrap_or_else(|| "ACCEPT".to_owned());
        records.push(NetworkRecord {
            protocol: proto,
            src,
            dst,
            dst_port: dport,
            action: Some(action.clone()),
            summary: format!("[{table}/{chain}] {line}"),
            attrs: vec![("table".to_owned(), table.clone()), ("chain".to_owned(), chain)],
            ..NetworkRecord::default()
        });
    }
    if records.is_empty() {
        return Err(Error::codec("iptables", "no `-A` / `-I` iptables rules found"));
    }
    Ok(NetworkDoc {
        net_kind: "firewall".to_owned(),
        title: Some("iptables Firewall Ruleset".to_owned()),
        origin: None,
        records,
    })
}

// 8. HAProxy config
fn parse_haproxy(text: &str) -> Result<NetworkDoc> {
    let mut section = "global".to_owned();
    let mut records = Vec::new();
    for raw_line in text.lines() {
        if records.len() >= MAX_NET_RECORDS {
            break;
        }
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let toks: Vec<&str> = line.split_whitespace().collect();
        if toks.len() < 2 {
            continue;
        }
        match toks[0] {
            "frontend" | "backend" | "listen" => {
                section = format!("{}:{}", toks[0], toks[1]);
            }
            "bind" => {
                let target = toks[1];
                let port = target
                    .rsplit(':')
                    .next()
                    .and_then(|p| p.parse::<u16>().ok());
                let is_tls = line.contains("ssl") || line.contains("crt");
                records.push(NetworkRecord {
                    protocol: if is_tls { "HTTPS" } else { "HTTP" }.to_owned(),
                    src: section.clone(),
                    dst: Some(target.to_owned()),
                    dst_port: port,
                    action: Some("BIND".to_owned()),
                    summary: format!("{section} bind {target}"),
                    ..NetworkRecord::default()
                });
            }
            "server" if toks.len() >= 3 => {
                let srv_name = toks[1];
                let addr = toks[2];
                let (host, port) = split_host_port(addr);
                records.push(NetworkRecord {
                    protocol: "BACKEND".to_owned(),
                    src: section.clone(),
                    dst: Some(host),
                    dst_port: port,
                    action: Some(srv_name.to_owned()),
                    summary: format!("{section} -> {srv_name} ({addr})"),
                    ..NetworkRecord::default()
                });
            }
            _ => {}
        }
    }
    if records.is_empty() {
        return Err(Error::codec("haproxy", "no HAProxy `bind` or `server` directives found"));
    }
    Ok(NetworkDoc {
        net_kind: "proxy".to_owned(),
        title: Some("HAProxy Configuration".to_owned()),
        origin: None,
        records,
    })
}

// 9. Nginx config
fn parse_nginx(text: &str) -> Result<NetworkDoc> {
    let mut cur_server = "default".to_owned();
    let mut cur_location = "/".to_owned();
    let mut records = Vec::new();
    for raw_line in text.lines() {
        if records.len() >= MAX_NET_RECORDS {
            break;
        }
        let line = raw_line
            .split('#')
            .next()
            .unwrap_or("")
            .trim()
            .trim_end_matches(';');
        if line.is_empty() {
            continue;
        }
        let toks: Vec<&str> = line.split_whitespace().collect();
        if toks.len() < 2 {
            continue;
        }
        match toks[0] {
            "server_name" => {
                toks[1].clone_into(&mut cur_server);
            }
            "location" => {
                toks[1].trim_end_matches('{').trim().clone_into(&mut cur_location);
            }
            "listen" => {
                let port = toks[1]
                    .rsplit(':')
                    .next()
                    .and_then(|p| p.parse::<u16>().ok());
                let is_ssl = line.contains("ssl") || port == Some(443);
                records.push(NetworkRecord {
                    protocol: if is_ssl { "HTTPS" } else { "HTTP" }.to_owned(),
                    src: cur_server.clone(),
                    dst: Some(toks[1].to_owned()),
                    dst_port: port,
                    action: Some("LISTEN".to_owned()),
                    summary: format!("listen {} ({})", toks[1], cur_server),
                    ..NetworkRecord::default()
                });
            }
            "proxy_pass" | "server" => {
                let target = toks[1].trim_end_matches(';');
                let stripped = target
                    .trim_start_matches("http://")
                    .trim_start_matches("https://");
                let (host, port) = split_host_port(stripped.split('/').next().unwrap_or(stripped));
                records.push(NetworkRecord {
                    protocol: "PROXY".to_owned(),
                    src: format!("{cur_server}{cur_location}"),
                    dst: Some(host),
                    dst_port: port,
                    action: Some(toks[0].to_ascii_uppercase()),
                    summary: format!("{cur_server}{cur_location} -> {target}"),
                    ..NetworkRecord::default()
                });
            }
            _ => {}
        }
    }
    if records.is_empty() {
        return Err(Error::codec("nginx", "no Nginx `listen`, `proxy_pass`, or `server` directives found"));
    }
    Ok(NetworkDoc {
        net_kind: "proxy".to_owned(),
        title: Some("Nginx Reverse Proxy Config".to_owned()),
        origin: None,
        records,
    })
}

// ---------------------------------------------------------------------------
// 6 Symbolic Network Operations
// ---------------------------------------------------------------------------

fn apply_filter(
    doc: &mut NetworkDoc,
    protocol: Option<&str>,
    port: Option<u16>,
    ip_or_host: Option<&str>,
    action: Option<&str>,
) {
    let proto_q = protocol.map(str::to_ascii_lowercase);
    let ip_q = ip_or_host.map(str::to_ascii_lowercase);
    let act_q = action.map(str::to_ascii_lowercase);

    let filtered: Vec<NetworkRecord> = doc
        .records
        .iter()
        .filter(|r| {
            if let Some(pq) = &proto_q
                && !r.protocol.to_ascii_lowercase().contains(pq)
            {
                return false;
            }
            if let Some(p) = port
                && r.dst_port != Some(p)
                && r.src_port != Some(p)
            {
                return false;
            }
            if let Some(iq) = &ip_q {
                let hit = r.src.to_ascii_lowercase().contains(iq)
                    || r.dst
                        .as_deref()
                        .is_some_and(|d| d.to_ascii_lowercase().contains(iq))
                    || r.summary.to_ascii_lowercase().contains(iq);
                if !hit {
                    return false;
                }
            }
            if let Some(aq) = &act_q
                && !r
                    .action
                    .as_deref()
                    .is_some_and(|a| a.to_ascii_lowercase().contains(aq))
            {
                return false;
            }
            true
        })
        .cloned()
        .collect();
    if !filtered.is_empty() {
        doc.records = filtered;
    }
}

fn apply_anonymize_ip(doc: &mut NetworkDoc, prefix_bits: u8) -> usize {
    let mut masked = 0usize;
    for r in &mut doc.records {
        let (s4, h1) = anonymize_ipv4_str(&r.src, prefix_bits);
        let (s6, h1v6) = anonymize_ipv6_str(&s4);
        r.src = s6;
        masked += h1 + h1v6;
        if let Some(dst) = r.dst.as_mut() {
            let (d4, h2) = anonymize_ipv4_str(dst, prefix_bits);
            let (d6, h2v6) = anonymize_ipv6_str(&d4);
            *dst = d6;
            masked += h2 + h2v6;
        }
        let (sum4, h3) = anonymize_ipv4_str(&r.summary, prefix_bits);
        let (sum6, h3v6) = anonymize_ipv6_str(&sum4);
        r.summary = sum6;
        masked += h3 + h3v6;
        if let Some(frame) = r.raw_frame.as_mut() {
            if frame.len() >= 34 && frame[12] == 0x08 && frame[13] == 0x00 {
                mask_ipv4_slice(&mut frame[26..30], prefix_bits);
                mask_ipv4_slice(&mut frame[30..34], prefix_bits);
                recalc_ethernet_checksums(frame);
                masked += 2;
            } else if frame.len() >= 54 && frame[12] == 0x86 && frame[13] == 0xdd {
                // Mask IPv6 /48 host bits (keep leading 6 bytes, zero trailing 10 bytes)
                frame[28..38].fill(0);
                frame[44..54].fill(0);
                masked += 2;
            }
        }
    }
    masked
}

fn anonymize_ipv6_str(s: &str) -> (String, usize) {
    // Only mask standalone colon-hex IPv6 tokens (at least 4 colons) to avoid timestamps
    let mut hits = 0usize;
    let tokens: Vec<String> = s
        .split(' ')
        .map(|tok| {
            let trimmed = tok.trim_matches(|c: char| matches!(c, '(' | ')' | ',' | ';'));
            let colon_count = trimmed.bytes().filter(|&b| b == b':').count();
            if colon_count >= 4
                && trimmed.bytes().all(|b| b.is_ascii_hexdigit() || b == b':')
                && !trimmed.ends_with("::0")
            {
                let prefix: Vec<&str> = trimmed.split(':').take(3).collect();
                let masked = format!("{}::0", prefix.join(":"));
                hits += 1;
                tok.replace(trimmed, &masked)
            } else {
                tok.to_owned()
            }
        })
        .collect();
    if hits == 0 {
        (s.to_owned(), 0)
    } else {
        (tokens.join(" "), hits)
    }
}

fn rfc1071_checksum(bytes: &[u8]) -> u16 {
    let mut sum: u32 = 0;
    let mut chunks = bytes.chunks_exact(2);
    for c in &mut chunks {
        sum = sum.wrapping_add(u32::from(u16::from_be_bytes([c[0], c[1]])));
    }
    if let Some(&rem) = chunks.remainder().first() {
        sum = sum.wrapping_add(u32::from(rem) << 8);
    }
    while (sum >> 16) != 0 {
        sum = (sum & 0xffff).wrapping_add(sum >> 16);
    }
    !(sum as u16)
}

fn rfc1071_ipv4_l4_checksum(src: [u8; 4], dst: [u8; 4], proto: u8, l4: &[u8]) -> u16 {
    let mut sum: u32 = 0;
    sum = sum.wrapping_add(u32::from(u16::from_be_bytes([src[0], src[1]])));
    sum = sum.wrapping_add(u32::from(u16::from_be_bytes([src[2], src[3]])));
    sum = sum.wrapping_add(u32::from(u16::from_be_bytes([dst[0], dst[1]])));
    sum = sum.wrapping_add(u32::from(u16::from_be_bytes([dst[2], dst[3]])));
    sum = sum.wrapping_add(u32::from(proto));
    sum = sum.wrapping_add(l4.len() as u32);
    let mut chunks = l4.chunks_exact(2);
    for c in &mut chunks {
        sum = sum.wrapping_add(u32::from(u16::from_be_bytes([c[0], c[1]])));
    }
    if let Some(&rem) = chunks.remainder().first() {
        sum = sum.wrapping_add(u32::from(rem) << 8);
    }
    while (sum >> 16) != 0 {
        sum = (sum & 0xffff).wrapping_add(sum >> 16);
    }
    !(sum as u16)
}

fn recalc_ethernet_checksums(frame: &mut [u8]) {
    if frame.len() < 34 || frame[12] != 0x08 || frame[13] != 0x00 {
        return;
    }
    let ihl = usize::from(frame[14] & 0x0f) * 4;
    if ihl < 20 || 14 + ihl > frame.len() {
        return;
    }
    let ip_total_len = (frame.len() - 14).min(usize::from(u16::MAX)) as u16;
    frame[16..18].copy_from_slice(&ip_total_len.to_be_bytes());
    frame[24] = 0;
    frame[25] = 0;
    let ip_cksum = rfc1071_checksum(&frame[14..14 + ihl]);
    frame[24..26].copy_from_slice(&ip_cksum.to_be_bytes());

    let proto = frame[23];
    let src = [frame[26], frame[27], frame[28], frame[29]];
    let dst = [frame[30], frame[31], frame[32], frame[33]];
    let l4 = &mut frame[14 + ihl..];
    if proto == 6 && l4.len() >= 20 {
        l4[16] = 0;
        l4[17] = 0;
        let tcp_cksum = rfc1071_ipv4_l4_checksum(src, dst, 6, l4);
        l4[16..18].copy_from_slice(&tcp_cksum.to_be_bytes());
    } else if proto == 17 && l4.len() >= 8 {
        let udp_len = l4.len().min(usize::from(u16::MAX)) as u16;
        l4[4..6].copy_from_slice(&udp_len.to_be_bytes());
        l4[6] = 0;
        l4[7] = 0;
        let udp_cksum = rfc1071_ipv4_l4_checksum(src, dst, 17, l4);
        let final_cksum = if udp_cksum == 0 { 0xffff } else { udp_cksum };
        l4[6..8].copy_from_slice(&final_cksum.to_be_bytes());
    }
}

fn mask_ipv4_slice(octs: &mut [u8], prefix_bits: u8) {
    if octs.len() < 4 {
        return;
    }
    match prefix_bits {
        8 => {
            octs[1] = 0;
            octs[2] = 0;
            octs[3] = 0;
        }
        16 => {
            octs[2] = 0;
            octs[3] = 0;
        }
        _ => {
            octs[3] = 0;
        }
    }
}

fn apply_dedupe(doc: &mut NetworkDoc) {
    if doc.net_kind == "flow" || doc.net_kind == "capture" {
        let mut flows: BTreeMap<String, NetworkRecord> = BTreeMap::new();
        for r in doc.records.drain(..) {
            let key = format!(
                "{}|{}|{}|{}",
                r.protocol,
                r.src,
                r.dst.as_deref().unwrap_or(""),
                r.dst_port.unwrap_or(0)
            );
            flows
                .entry(key)
                .and_modify(|existing| {
                    existing.bytes = Some(
                        existing
                            .bytes
                            .unwrap_or(0)
                            .saturating_add(r.bytes.unwrap_or(0)),
                    );
                    existing.packets = Some(
                        existing
                            .packets
                            .unwrap_or(1)
                            .saturating_add(r.packets.unwrap_or(1)),
                    );
                })
                .or_insert(r);
        }
        doc.records = flows.into_values().collect();
        return;
    }
    let mut seen = BTreeSet::new();
    doc.records.retain(|r| {
        let key = format!(
            "{}|{}|{}|{}",
            r.protocol,
            r.src,
            r.dst.as_deref().unwrap_or(""),
            r.dst_port.unwrap_or(0)
        );
        seen.insert(key)
    });
}

fn apply_sort(doc: &mut NetworkDoc, by: &str, descending: bool) {
    match by.trim().to_ascii_lowercase().as_str() {
        "bytes" | "size" => doc.records.sort_by_key(|r| r.bytes.unwrap_or(0)),
        "port" => doc.records.sort_by_key(|r| r.dst_port.unwrap_or(0)),
        "name" | "src" | "host" => doc
            .records
            .sort_by_key(|a| a.src.to_ascii_lowercase()),
        _ => doc.records.sort_by_key(|r| r.timestamp_ms.unwrap_or(0)),
    }
    if descending {
        doc.records.reverse();
    }
}

fn apply_strip_payload(doc: &mut NetworkDoc) -> usize {
    let mut count = 0usize;
    for r in &mut doc.records {
        if let Some(frame) = r.raw_frame.as_mut()
            && frame.len() > 54
        {
            let keep = if frame[12] == 0x08 && frame[13] == 0x00 {
                let ihl = (usize::from(frame[14] & 0x0f) * 4).max(20);
                let l4_hdr = match frame[23] {
                    17 | 1 => 8,
                    _ => 20,
                };
                (14 + ihl + l4_hdr).min(frame.len())
            } else {
                54
            };
            frame.truncate(keep);
            recalc_ethernet_checksums(frame);
            r.bytes = Some(frame.len() as u64);
            count += 1;
        }
        for (k, v) in &mut r.attrs {
            let kl = k.to_ascii_lowercase();
            if (kl.contains("pass") || kl.contains("secret") || kl.contains("auth"))
                && v != "[REDACTED]"
            {
                "[REDACTED]".clone_into(v);
                count += 1;
            }
        }
    }
    count
}

// Pure-Rust BPF-style boolean filter evaluator (panic-free, bounded depth)
fn tokenize_bpf(expr: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let chars: Vec<char> = expr.chars().collect();
    let mut i = 0usize;
    while i < chars.len() && tokens.len() < 128 {
        let ch = chars[i];
        if ch.is_whitespace() {
            if !cur.is_empty() {
                tokens.push(std::mem::take(&mut cur));
            }
            i += 1;
            continue;
        }
        if matches!(ch, '(' | ')' | '!') {
            if !cur.is_empty() {
                tokens.push(std::mem::take(&mut cur));
            }
            tokens.push(ch.to_string());
            i += 1;
            continue;
        }
        if matches!(ch, '>' | '<' | '=') {
            if !cur.is_empty() {
                tokens.push(std::mem::take(&mut cur));
            }
            if i + 1 < chars.len() && chars[i + 1] == '=' {
                tokens.push(format!("{ch}="));
                i += 2;
            } else {
                tokens.push(ch.to_string());
                i += 1;
            }
            continue;
        }
        if (ch == '&' || ch == '|') && i + 1 < chars.len() && chars[i + 1] == ch {
            if !cur.is_empty() {
                tokens.push(std::mem::take(&mut cur));
            }
            tokens.push(if ch == '&' { "and" } else { "or" }.to_owned());
            i += 2;
            continue;
        }
        cur.push(ch.to_ascii_lowercase());
        i += 1;
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }
    tokens
}

fn eval_bpf_or(tokens: &[String], pos: &mut usize, r: &NetworkRecord, depth: usize) -> bool {
    if depth > 16 {
        return true;
    }
    let mut lhs = eval_bpf_and(tokens, pos, r, depth + 1);
    while tokens.get(*pos).is_some_and(|t| t == "or") {
        *pos += 1;
        let rhs = eval_bpf_and(tokens, pos, r, depth + 1);
        lhs = lhs || rhs;
    }
    lhs
}

fn eval_bpf_and(tokens: &[String], pos: &mut usize, r: &NetworkRecord, depth: usize) -> bool {
    let mut lhs = eval_bpf_not(tokens, pos, r, depth + 1);
    while tokens.get(*pos).is_some_and(|t| t == "and") {
        *pos += 1;
        let rhs = eval_bpf_not(tokens, pos, r, depth + 1);
        lhs = lhs && rhs;
    }
    lhs
}

fn eval_bpf_not(tokens: &[String], pos: &mut usize, r: &NetworkRecord, depth: usize) -> bool {
    if tokens.get(*pos).is_some_and(|t| t == "not" || t == "!") {
        *pos += 1;
        return !eval_bpf_not(tokens, pos, r, depth + 1);
    }
    if tokens.get(*pos).is_some_and(|t| t == "(") {
        *pos += 1;
        let val = eval_bpf_or(tokens, pos, r, depth + 1);
        if tokens.get(*pos).is_some_and(|t| t == ")") {
            *pos += 1;
        }
        return val;
    }
    eval_bpf_atom(tokens, pos, r)
}

#[expect(clippy::too_many_lines, reason = "BPF primary predicate dispatcher")]
fn eval_bpf_atom(tokens: &[String], pos: &mut usize, r: &NetworkRecord) -> bool {
    let Some(tok) = tokens.get(*pos) else {
        return true;
    };
    *pos += 1;
    let proto_low = r.protocol.to_ascii_lowercase();
    match tok.as_str() {
        "tcp" | "udp" | "icmp" | "dns" | "http" | "https" | "icmpv6" => {
            proto_low == *tok || r.summary.to_ascii_lowercase().contains(tok.as_str())
        }
        "ipv4" => parse_ipv4_bytes(&r.src).is_some(),
        "ipv6" => r.src.contains(':'),
        "syn" | "ack" | "fin" | "rst" => r
            .attrs
            .iter()
            .any(|(k, v)| k == "tcp_flags" && v.to_ascii_lowercase().contains(tok.as_str())),
        "port" => {
            if let Some(p) = tokens.get(*pos).and_then(|s| s.parse::<u16>().ok()) {
                *pos += 1;
                r.src_port == Some(p) || r.dst_port == Some(p)
            } else {
                false
            }
        }
        "host" => {
            if let Some(h) = tokens.get(*pos) {
                *pos += 1;
                r.src.to_ascii_lowercase().contains(h.as_str())
                    || r.dst
                        .as_deref()
                        .is_some_and(|d| d.to_ascii_lowercase().contains(h.as_str()))
            } else {
                false
            }
        }
        "src" | "dst" => {
            let is_src = tok == "src";
            let next = tokens.get(*pos).map(String::as_str);
            if next == Some("port") {
                *pos += 1;
                if let Some(p) = tokens.get(*pos).and_then(|s| s.parse::<u16>().ok()) {
                    *pos += 1;
                    return if is_src { r.src_port == Some(p) } else { r.dst_port == Some(p) };
                }
                return false;
            }
            if next == Some("host") {
                *pos += 1;
            }
            if let Some(h) = tokens.get(*pos) {
                *pos += 1;
                if is_src {
                    r.src.to_ascii_lowercase().contains(h.as_str())
                } else {
                    r.dst
                        .as_deref()
                        .is_some_and(|d| d.to_ascii_lowercase().contains(h.as_str()))
                }
            } else {
                false
            }
        }
        "len" | "length" => {
            let op = tokens.get(*pos).map_or("", String::as_str);
            if matches!(op, ">" | "<" | ">=" | "<=" | "=" | "==") {
                *pos += 1;
                if let Some(n) = tokens.get(*pos).and_then(|s| s.parse::<u64>().ok()) {
                    *pos += 1;
                    let b = r.bytes.unwrap_or(0);
                    return match op {
                        ">" => b > n,
                        "<" => b < n,
                        ">=" => b >= n,
                        "<=" => b <= n,
                        _ => b == n,
                    };
                }
            }
            false
        }
        "greater" => {
            if let Some(n) = tokens.get(*pos).and_then(|s| s.parse::<u64>().ok()) {
                *pos += 1;
                r.bytes.unwrap_or(0) >= n
            } else {
                false
            }
        }
        "less" => {
            if let Some(n) = tokens.get(*pos).and_then(|s| s.parse::<u64>().ok()) {
                *pos += 1;
                r.bytes.unwrap_or(0) <= n
            } else {
                false
            }
        }
        other => {
            r.summary.to_ascii_lowercase().contains(other)
                || r.src.to_ascii_lowercase().contains(other)
                || r.dst
                    .as_deref()
                    .is_some_and(|d| d.to_ascii_lowercase().contains(other))
        }
    }
}

fn apply_filter_bpf(doc: &mut NetworkDoc, expr: &str) {
    let tokens = tokenize_bpf(expr);
    if tokens.is_empty() {
        return;
    }
    let filtered: Vec<NetworkRecord> = doc
        .records
        .iter()
        .filter(|r| {
            let mut pos = 0usize;
            eval_bpf_or(&tokens, &mut pos, r, 0)
        })
        .cloned()
        .collect();
    if !filtered.is_empty() {
        doc.records = filtered;
    }
}

fn apply_extract_dns(doc: &mut NetworkDoc) -> usize {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for r in &doc.records {
        if let Some((_, qname)) = r.attrs.iter().find(|(k, _)| k == "dns_query") {
            let qtype = r
                .attrs
                .iter()
                .find(|(k, _)| k == "dns_qtype")
                .map_or("A", |(_, v)| v.as_str());
            let key = format!("{qtype}|{qname}");
            if seen.insert(key) {
                out.push(NetworkRecord {
                    timestamp_ms: r.timestamp_ms,
                    timestamp_str: r.timestamp_str.clone(),
                    protocol: qtype.to_owned(),
                    src: qname.clone(),
                    dst: r.dst.clone().or_else(|| Some("127.0.0.1".to_owned())),
                    dst_port: Some(53),
                    ttl: Some(300),
                    bytes: r.bytes,
                    summary: format!("DNS {qtype} {qname}"),
                    attrs: vec![
                        ("dns_query".to_owned(), qname.clone()),
                        ("dns_qtype".to_owned(), qtype.to_owned()),
                    ],
                    ..NetworkRecord::default()
                });
            }
        } else if matches!(
            r.protocol.to_ascii_uppercase().as_str(),
            "A" | "AAAA" | "CNAME" | "MX" | "TXT" | "NS" | "SOA" | "PTR" | "SRV" | "DNS"
        ) {
            let key = format!("{}|{}|{}", r.protocol, r.src, r.dst.as_deref().unwrap_or(""));
            if seen.insert(key) {
                out.push(r.clone());
            }
        }
    }
    if !out.is_empty() {
        "dns".clone_into(&mut doc.net_kind);
        doc.records = out;
    }
    doc.records.len()
}

// ---------------------------------------------------------------------------
// Inspection Builder
// ---------------------------------------------------------------------------

pub(crate) fn build_network_info(doc: &NetworkDoc) -> NetworkInfo {
    let mut total_bytes = 0u64;
    let mut endpoints = BTreeSet::new();
    let mut proto_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut talker_bytes: BTreeMap<String, u64> = BTreeMap::new();
    let mut dns_queries_set = BTreeSet::new();
    let mut tcp_syn_count = 0usize;
    let mut ip_findings = 0usize;
    let mut insecure_findings = Vec::new();
    let mut preview_records = Vec::new();

    for r in &doc.records {
        let b = r.bytes.unwrap_or(0);
        total_bytes = total_bytes.saturating_add(b);
        *proto_counts.entry(r.protocol.clone()).or_insert(0) += 1;
        if !r.src.is_empty() {
            endpoints.insert(r.src.clone());
            ip_findings += count_ipv4_in_str(&r.src);
            if b > 0 {
                *talker_bytes.entry(r.src.clone()).or_insert(0) += b;
            }
        }
        if let Some(dst) = &r.dst
            && !dst.is_empty()
        {
            endpoints.insert(dst.clone());
            ip_findings += count_ipv4_in_str(dst);
        }
        for (k, v) in &r.attrs {
            if k == "dns_query" && !v.is_empty() {
                dns_queries_set.insert(v.clone());
            } else if k == "tcp_flags" && v.contains("SYN") {
                tcp_syn_count += 1;
            }
        }
        if doc.net_kind == "dns" && !r.src.is_empty() && r.src != "@" {
            dns_queries_set.insert(r.src.clone());
        }
        if let Some(port) = r.dst_port
            && matches!(port, 21 | 23 | 80)
            && !r
                .action
                .as_deref()
                .is_some_and(|a| a.eq_ignore_ascii_case("DROP") || a.eq_ignore_ascii_case("REJECT"))
            && insecure_findings.len() < 16
        {
            insecure_findings.push(format!("{}: cleartext port {port}", r.src));
        }
        if preview_records.len() < 24 {
            preview_records.push(NetworkRecordPreview {
                timestamp: r.timestamp_str.clone(),
                protocol: r.protocol.clone(),
                src: truncate_str(&r.src, 32),
                dst: r.dst.as_deref().map(|d| truncate_str(d, 32)),
                port: r.dst_port,
                bytes: r.bytes,
                summary: truncate_str(&r.summary, 88),
            });
        }
    }

    let mut top_talkers: Vec<(String, u64)> = talker_bytes.into_iter().collect();
    top_talkers.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    top_talkers.truncate(8);

    NetworkInfo {
        net_kind: doc.net_kind.clone(),
        record_count: doc.records.len(),
        total_bytes,
        endpoints: endpoints.into_iter().take(16).collect(),
        protocols: proto_counts.into_iter().collect(),
        ip_findings,
        insecure_findings,
        dns_queries: dns_queries_set.into_iter().take(16).collect(),
        top_talkers,
        tcp_syn_count,
        preview_records,
    }
}

// ---------------------------------------------------------------------------
// Encoders across all 9 formats + JSON, CSV, Markdown, HTML, SVG, PNG
// ---------------------------------------------------------------------------

fn encode_network(doc: &NetworkDoc, target: Format) -> Result<Vec<u8>> {
    let info = build_network_info(doc);
    match target {
        Format::Pcap => Ok(encode_pcap(doc)),
        Format::Pcapng => Ok(encode_pcapng(doc)),
        Format::DnsZone => Ok(encode_dns_zone(doc)),
        Format::Hosts => Ok(encode_hosts(doc)),
        Format::Netflow => Ok(encode_netflow(doc)),
        Format::Zeek => Ok(encode_zeek(doc)),
        Format::Iptables => Ok(encode_iptables(doc)),
        Format::Haproxy => Ok(encode_haproxy(doc)),
        Format::Nginx => Ok(encode_nginx(doc)),
        Format::JsonData => Ok(encode_json_report(doc, &info).into_bytes()),
        Format::Csv => Ok(encode_csv_report(doc).into_bytes()),
        Format::Markdown => Ok(encode_markdown_report(doc, &info).into_bytes()),
        Format::Html => Ok(encode_html_report(doc, &info).into_bytes()),
        Format::Svg => Ok(render_network_svg(doc, &info).into_bytes()),
        Format::Png => {
            let svg = render_network_svg(doc, &info);
            let res = crate::engines::svg::process(svg.as_bytes(), Format::Png, &[], None)?;
            Ok(res.0)
        }
        _ => Err(Error::UnsupportedConversion {
            from: Format::Pcap.to_string(),
            to: target.to_string(),
        }),
    }
}

fn synthesize_eth_ipv4_frame(r: &NetworkRecord) -> Vec<u8> {
    if let Some(raw) = &r.raw_frame
        && raw.len() >= 14
    {
        return raw.clone();
    }
    let src_ip = parse_ipv4_bytes(&r.src).unwrap_or([10, 0, 0, 1]);
    let dst_ip = r
        .dst
        .as_deref()
        .and_then(parse_ipv4_bytes)
        .unwrap_or([10, 0, 0, 2]);
    let proto_num: u8 = match r.protocol.to_ascii_uppercase().as_str() {
        "UDP" => 17,
        "ICMP" => 1,
        _ => 6,
    };
    let sport = r.src_port.unwrap_or(51_000).to_be_bytes();
    let dport = r.dst_port.unwrap_or(443).to_be_bytes();
    let mut frame = vec![0u8; 54];
    // Ethernet header: ethertype 0x0800 IPv4
    frame[12] = 0x08;
    frame[13] = 0x00;
    // IPv4 header (20 bytes)
    frame[14] = 0x45;
    let total_ip_len = 40u16.to_be_bytes();
    frame[16] = total_ip_len[0];
    frame[17] = total_ip_len[1];
    frame[22] = 64; // TTL
    frame[23] = proto_num;
    frame[26..30].copy_from_slice(&src_ip);
    frame[30..34].copy_from_slice(&dst_ip);
    // TCP/UDP header (20 bytes)
    frame[34..36].copy_from_slice(&sport);
    frame[36..38].copy_from_slice(&dport);
    frame[46] = 0x50; // TCP data offset 5
    frame
}

fn encode_pcap(doc: &NetworkDoc) -> Vec<u8> {
    let mut out = Vec::with_capacity(24 + doc.records.len() * 80);
    // Little-endian libpcap global header (24 bytes)
    out.extend_from_slice(&[0xd4, 0xc3, 0xb2, 0xa1]);
    out.extend_from_slice(&2u16.to_le_bytes()); // major
    out.extend_from_slice(&4u16.to_le_bytes()); // minor
    out.extend_from_slice(&0i32.to_le_bytes()); // thiszone
    out.extend_from_slice(&0u32.to_le_bytes()); // sigfigs
    out.extend_from_slice(&65_535u32.to_le_bytes()); // snaplen
    out.extend_from_slice(&1u32.to_le_bytes()); // LINKTYPE_ETHERNET

    for (idx, r) in doc.records.iter().enumerate() {
        let frame = synthesize_eth_ipv4_frame(r);
        let ts_ms = r
            .timestamp_ms
            .unwrap_or(1_766_793_600_000 + (idx as i64) * 10);
        let secs = ts_ms.div_euclid(1000).max(0) as u32;
        let micros = (ts_ms.rem_euclid(1000) * 1000) as u32;
        let incl_len = frame.len() as u32;
        let orig_len = r.bytes.map_or(incl_len, |b| (b as u32).max(incl_len));
        out.extend_from_slice(&secs.to_le_bytes());
        out.extend_from_slice(&micros.to_le_bytes());
        out.extend_from_slice(&incl_len.to_le_bytes());
        out.extend_from_slice(&orig_len.to_le_bytes());
        out.extend_from_slice(&frame);
    }
    out
}

fn encode_pcapng(doc: &NetworkDoc) -> Vec<u8> {
    let mut out = Vec::with_capacity(128 + doc.records.len() * 96);
    // Section Header Block (28 bytes)
    out.extend_from_slice(&0x0a0d_0d0au32.to_le_bytes());
    out.extend_from_slice(&28u32.to_le_bytes());
    out.extend_from_slice(&0x1a2b_3c4du32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&u64::MAX.to_le_bytes());
    out.extend_from_slice(&28u32.to_le_bytes());

    // Interface Description Block (20 bytes)
    out.extend_from_slice(&0x0000_0001u32.to_le_bytes());
    out.extend_from_slice(&20u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // Ethernet
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&65_535u32.to_le_bytes());
    out.extend_from_slice(&20u32.to_le_bytes());

    for (idx, r) in doc.records.iter().enumerate() {
        let frame = synthesize_eth_ipv4_frame(r);
        let pad = (4 - (frame.len() % 4)) % 4;
        let blen = (32 + frame.len() + pad) as u32;
        let ts_us = (r
            .timestamp_ms
            .unwrap_or(1_766_793_600_000 + (idx as i64) * 10)
            .max(0) as u64)
            * 1000;
        let ts_hi = (ts_us >> 32) as u32;
        let ts_lo = (ts_us & 0xffff_ffff) as u32;
        let cap_len = frame.len() as u32;
        let orig_len = r.bytes.map_or(cap_len, |b| (b as u32).max(cap_len));
        out.extend_from_slice(&0x0000_0006u32.to_le_bytes());
        out.extend_from_slice(&blen.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes()); // interface_id
        out.extend_from_slice(&ts_hi.to_le_bytes());
        out.extend_from_slice(&ts_lo.to_le_bytes());
        out.extend_from_slice(&cap_len.to_le_bytes());
        out.extend_from_slice(&orig_len.to_le_bytes());
        out.extend_from_slice(&frame);
        out.extend(std::iter::repeat_n(0u8, pad));
        out.extend_from_slice(&blen.to_le_bytes());
    }
    out
}

fn encode_dns_zone(doc: &NetworkDoc) -> Vec<u8> {
    let origin = doc.origin.as_deref().unwrap_or("example.com.");
    let mut out = format!("$ORIGIN {origin}\n$TTL 3600\n");
    for r in &doc.records {
        let owner = if r.src.is_empty() { "@" } else { r.src.as_str() };
        let rtype = match r.protocol.to_ascii_uppercase().as_str() {
            "SOA" | "NS" | "A" | "AAAA" | "CNAME" | "MX" | "TXT" | "SRV" | "CAA" | "PTR" => {
                r.protocol.to_ascii_uppercase()
            }
            _ => "TXT".to_owned(),
        };
        let ttl = r.ttl.unwrap_or(3600);
        let rdata = r.dst.as_deref().unwrap_or(&r.summary);
        let formatted = if rtype == "TXT" && !rdata.starts_with('"') {
            format!("\"{}\"", rdata.replace('"', ""))
        } else {
            rdata.to_owned()
        };
        let _ = writeln!(out, "{owner} {ttl} IN {rtype} {formatted}");
    }
    out.into_bytes()
}

fn encode_hosts(doc: &NetworkDoc) -> Vec<u8> {
    let mut out = String::from("# Export2 Hosts Table\n");
    for (idx, r) in doc.records.iter().enumerate() {
        let ip = r
            .dst
            .as_deref()
            .filter(|s| looks_like_ip(s))
            .or_else(|| looks_like_ip(&r.src).then_some(r.src.as_str()))
            .unwrap_or("127.0.0.1");
        let host = if !looks_like_ip(&r.src) && !r.src.is_empty() {
            r.src.trim_end_matches('.').replace(char::is_whitespace, "-")
        } else {
            format!("host-{}.local", idx + 1)
        };
        let _ = writeln!(out, "{ip}\t{host}");
    }
    out.into_bytes()
}

fn encode_netflow(doc: &NetworkDoc) -> Vec<u8> {
    let flows: Vec<serde_json::Value> = doc
        .records
        .iter()
        .map(|r| {
            serde_json::json!({
                "ts_ms": r.timestamp_ms,
                "src_ip": r.src,
                "dst_ip": r.dst.as_deref().unwrap_or("0.0.0.0"),
                "src_port": r.src_port.unwrap_or(0),
                "dst_port": r.dst_port.unwrap_or(0),
                "proto": r.protocol,
                "bytes": r.bytes.unwrap_or(0),
                "packets": r.packets.unwrap_or(1),
            })
        })
        .collect();
    serde_json::to_vec_pretty(&serde_json::json!({ "flows": flows }))
        .unwrap_or_else(|_| b"{}".to_vec())
}

fn encode_zeek(doc: &NetworkDoc) -> Vec<u8> {
    let mut out = String::from(
        "#separator \\x09\n#fields\tts\tuid\tid.orig_h\tid.orig_p\tid.resp_h\tid.resp_p\tproto\torig_bytes\tresp_bytes\n",
    );
    for (idx, r) in doc.records.iter().enumerate() {
        let ts_s = (r.timestamp_ms.unwrap_or(1_766_793_600_000) as f64) / 1000.0;
        let _ = writeln!(
            out,
            "{ts_s:.3}\tC{idx:06}\t{}\t{}\t{}\t{}\t{}\t{}\t0",
            r.src,
            r.src_port.unwrap_or(0),
            r.dst.as_deref().unwrap_or("-"),
            r.dst_port.unwrap_or(0),
            r.protocol.to_ascii_lowercase(),
            r.bytes.unwrap_or(0)
        );
    }
    out.into_bytes()
}

fn encode_iptables(doc: &NetworkDoc) -> Vec<u8> {
    let mut out = String::from("*filter\n:INPUT ACCEPT [0:0]\n:OUTPUT ACCEPT [0:0]\n");
    for r in &doc.records {
        let proto = match r.protocol.to_ascii_lowercase().as_str() {
            "udp" => "udp",
            "icmp" => "icmp",
            _ => "tcp",
        };
        let src = if looks_like_ip(&r.src) || r.src.contains('/') {
            r.src.as_str()
        } else {
            "0.0.0.0/0"
        };
        let port_part = r
            .dst_port
            .map_or_else(String::new, |p| format!(" --dport {p}"));
        let action = r.action.as_deref().unwrap_or("ACCEPT");
        let _ = writeln!(out, "-A INPUT -p {proto} -s {src}{port_part} -j {action}");
    }
    out.push_str("COMMIT\n");
    out.into_bytes()
}

fn encode_haproxy(doc: &NetworkDoc) -> Vec<u8> {
    let mut out = String::from("frontend export2_in\n    bind *:443 ssl crt /etc/ssl/site.pem\n    default_backend export2_be\n\nbackend export2_be\n");
    for (idx, r) in doc.records.iter().enumerate() {
        let dst = r
            .dst
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or(&r.src);
        let port = r.dst_port.unwrap_or(8080);
        let _ = writeln!(out, "    server srv{} {dst}:{port} check", idx + 1);
    }
    out.into_bytes()
}

fn encode_nginx(doc: &NetworkDoc) -> Vec<u8> {
    let mut out = String::from("server {\n    listen 443 ssl;\n    server_name export2.local;\n");
    for (idx, r) in doc.records.iter().enumerate() {
        let dst = r
            .dst
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or(&r.src);
        let port = r.dst_port.unwrap_or(8080);
        let _ = writeln!(
            out,
            "    location /route{} {{\n        proxy_pass http://{dst}:{port};\n    }}",
            idx + 1
        );
    }
    out.push_str("}\n");
    out.into_bytes()
}

fn encode_json_report(doc: &NetworkDoc, info: &NetworkInfo) -> String {
    let records: Vec<serde_json::Value> = doc
        .records
        .iter()
        .map(|r| {
            serde_json::json!({
                "timestamp": r.timestamp_str,
                "protocol": r.protocol,
                "src": r.src,
                "dst": r.dst,
                "src_port": r.src_port,
                "dst_port": r.dst_port,
                "bytes": r.bytes,
                "packets": r.packets,
                "action": r.action,
                "summary": r.summary,
            })
        })
        .collect();
    serde_json::to_string_pretty(&serde_json::json!({
        "net_kind": info.net_kind,
        "record_count": info.record_count,
        "total_bytes": info.total_bytes,
        "endpoints": info.endpoints,
        "protocols": info.protocols,
        "ip_findings": info.ip_findings,
        "insecure_findings": info.insecure_findings,
        "records": records,
    }))
    .unwrap_or_else(|_| "{}".to_owned())
}

fn encode_csv_report(doc: &NetworkDoc) -> String {
    let mut out = String::from("timestamp,protocol,src,dst,port,bytes,summary\n");
    for r in &doc.records {
        let _ = writeln!(
            out,
            "{},{},{},{},{},{},{}",
            csv_cell(r.timestamp_str.as_deref().unwrap_or("")),
            csv_cell(&r.protocol),
            csv_cell(&r.src),
            csv_cell(r.dst.as_deref().unwrap_or("")),
            r.dst_port.map_or_else(String::new, |p| p.to_string()),
            r.bytes.map_or_else(String::new, |b| b.to_string()),
            csv_cell(&r.summary),
        );
    }
    out
}

fn encode_markdown_report(doc: &NetworkDoc, info: &NetworkInfo) -> String {
    let mut out = String::new();
    let title = doc.title.as_deref().unwrap_or("Network Report");
    let _ = writeln!(out, "# {title}\n");
    let _ = writeln!(
        out,
        "- **Kind:** `{}` | **Records:** {} | **Total Bytes:** {} | **Unmasked IPs:** {} | **Insecure Findings:** {}",
        info.net_kind,
        info.record_count,
        info.total_bytes,
        info.ip_findings,
        info.insecure_findings.len()
    );
    out.push_str("\n| Protocol | Source | Destination | Port | Bytes | Summary |\n| :--- | :--- | :--- | ---: | ---: | :--- |\n");
    for r in doc.records.iter().take(128) {
        let _ = writeln!(
            out,
            "| `{}` | `{}` | `{}` | {} | {} | {} |",
            r.protocol,
            r.src.replace('|', "\\|"),
            r.dst.as_deref().unwrap_or("-").replace('|', "\\|"),
            r.dst_port.map_or_else(|| "-".to_owned(), |p| p.to_string()),
            r.bytes.map_or_else(|| "-".to_owned(), |b| b.to_string()),
            truncate_str(&r.summary, 64).replace('|', "\\|"),
        );
    }
    out
}

fn encode_html_report(doc: &NetworkDoc, info: &NetworkInfo) -> String {
    let svg = render_network_svg(doc, info);
    let title = doc.title.as_deref().unwrap_or("Network Report");
    let mut rows = String::new();
    for r in doc.records.iter().take(128) {
        let _ = writeln!(
            rows,
            "<tr><td><code>{}</code></td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            xml_escape(&r.protocol),
            xml_escape(&r.src),
            xml_escape(r.dst.as_deref().unwrap_or("-")),
            r.dst_port.map_or_else(|| "-".to_owned(), |p| p.to_string()),
            xml_escape(&truncate_str(&r.summary, 80)),
        );
    }
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{}</title>\
<style>body{{font-family:system-ui,sans-serif;background:#0b1120;color:#e2e8f0;margin:24px}}\
table{{width:100%;border-collapse:collapse;margin-top:16px}}th,td{{border-bottom:1px solid #1e293b;padding:8px;text-align:left;font-size:13px}}\
code{{color:#38bdf8}}</style></head><body>{svg}<table><thead><tr><th>Protocol</th><th>Source</th><th>Destination</th><th>Port</th><th>Summary</th></tr></thead><tbody>{rows}</tbody></table></body></html>",
        xml_escape(title)
    )
}

// ---------------------------------------------------------------------------
// Dark-Slate Network Flow / Topology / DNS / Firewall SVG Renderer
// ---------------------------------------------------------------------------

#[expect(
    clippy::too_many_lines,
    reason = "SVG network topology and metrics dashboard renderer"
)]
pub(crate) fn render_network_svg(doc: &NetworkDoc, info: &NetworkInfo) -> String {
    let mut svg = String::with_capacity(8192);
    svg.push_str("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 960 560\" width=\"960\" height=\"560\">");
    svg.push_str("<rect width=\"960\" height=\"560\" rx=\"14\" fill=\"#0b1120\"/>");
    svg.push_str("<rect x=\"1\" y=\"1\" width=\"958\" height=\"558\" rx=\"13\" fill=\"none\" stroke=\"#1e293b\" stroke-width=\"1.5\"/>");

    let badge = info.net_kind.to_uppercase();
    let title = doc.title.as_deref().unwrap_or("Network Capture & Topology");
    let _ = writeln!(
        svg,
        "<rect x=\"24\" y=\"20\" width=\"104\" height=\"26\" rx=\"6\" fill=\"#10b981\" fill-opacity=\"0.20\" stroke=\"#34d399\" stroke-width=\"1\"/>\
<text x=\"76\" y=\"37\" text-anchor=\"middle\" font-family=\"ui-monospace,monospace\" font-size=\"11\" font-weight=\"700\" fill=\"#6ee7b7\">{}</text>",
        xml_escape(&badge)
    );
    let _ = writeln!(
        svg,
        "<text x=\"140\" y=\"39\" font-family=\"ui-sans-serif,system-ui,sans-serif\" font-size=\"18\" font-weight=\"700\" fill=\"#f8fafc\">{}</text>",
        xml_escape(&truncate_str(title, 40))
    );

    let sub = format!(
        "{} records | {} bytes | {} endpoints | {} IPs | {} insecure",
        info.record_count,
        info.total_bytes,
        info.endpoints.len(),
        info.ip_findings,
        info.insecure_findings.len()
    );
    let _ = writeln!(
        svg,
        "<text id=\"net-metrics-badge\" x=\"24\" y=\"64\" font-family=\"ui-monospace,monospace\" font-size=\"11.5\" fill=\"#94a3b8\">{}</text>",
        xml_escape(&sub)
    );

    let (pill_col, pill_txt_col, pill_lbl) = if info.insecure_findings.is_empty() {
        ("#10b981", "#6ee7b7", "NETWORK OK".to_owned())
    } else {
        ("#f59e0b", "#fcd34d", format!("{} INSECURE", info.insecure_findings.len()))
    };
    let _ = writeln!(
        svg,
        "<rect x=\"784\" y=\"20\" width=\"152\" height=\"26\" rx=\"6\" fill=\"{pill_col}\" fill-opacity=\"0.16\" stroke=\"{pill_col}\" stroke-width=\"1\"/>\
<text x=\"860\" y=\"37\" text-anchor=\"middle\" font-family=\"ui-monospace,monospace\" font-size=\"11\" font-weight=\"700\" fill=\"{pill_txt_col}\">{}</text>",
        xml_escape(&pill_lbl)
    );

    svg.push_str("<g id=\"net-diagram\">");
    svg.push_str("<rect x=\"24\" y=\"82\" width=\"912\" height=\"424\" rx=\"10\" fill=\"#0f172a\" stroke=\"#1e293b\" stroke-width=\"1\"/>");
    let hdr = match info.net_kind.as_str() {
        "capture" => "PACKET CAPTURE PROTOCOL & VOLUME FLOWS",
        "flow" => "NETFLOW / ZEEK TRAFFIC MATRIX",
        "dns" => "DNS ZONE & HOSTS RESOLUTION RECORDS",
        "firewall" => "IPTABLES FIREWALL RULE EVALUATION",
        _ => "REVERSE PROXY & LOAD BALANCER ROUTES",
    };
    let _ = writeln!(
        svg,
        "<text x=\"40\" y=\"104\" font-family=\"ui-sans-serif,system-ui,sans-serif\" font-size=\"11\" font-weight=\"600\" fill=\"#94a3b8\">{}</text>",
        xml_escape(hdr)
    );

    let max_b = doc
        .records
        .iter()
        .take(12)
        .map(|r| r.bytes.unwrap_or(64).max(1) as f64)
        .fold(1.0f64, f64::max);

    for (idx, r) in doc.records.iter().take(12).enumerate() {
        let y = 122.0 + (idx as f64) * 31.0;
        let metric = r.bytes.unwrap_or(64).max(1) as f64;
        let bar_w = ((metric / max_b) * 310.0).clamp(10.0, 310.0);
        let col = match r.protocol.as_str() {
            "TCP" | "HTTPS" => "#38bdf8",
            "UDP" | "A" | "AAAA" => "#34d399",
            "ICMP" | "MX" | "TXT" => "#a78bfa",
            "HTTP" => "#fbbf24",
            _ => "#fb923c",
        };
        let dst_s = r.dst.as_deref().unwrap_or("-");
        let label = truncate_str(&format!("[{}] {} -> {}", r.protocol, r.src, dst_s), 44);
        let right = if let Some(b) = r.bytes {
            format!("{b} B")
        } else if let Some(p) = r.dst_port {
            format!(":{p}")
        } else if let Some(ttl) = r.ttl {
            format!("TTL {ttl}")
        } else {
            r.action.clone().unwrap_or_else(|| r.protocol.clone())
        };
        let _ = writeln!(
            svg,
            "<text x=\"40\" y=\"{:.1}\" font-family=\"ui-monospace,monospace\" font-size=\"11\" fill=\"#f1f5f9\">{}</text>\
<rect x=\"435\" y=\"{:.1}\" width=\"{bar_w:.1}\" height=\"14\" rx=\"4\" fill=\"{col}\" fill-opacity=\"0.82\"/>\
<text x=\"920\" y=\"{:.1}\" text-anchor=\"end\" font-family=\"ui-monospace,monospace\" font-size=\"10.5\" fill=\"#94a3b8\">{}</text>",
            y + 11.0,
            xml_escape(&label),
            y,
            y + 11.0,
            xml_escape(&right)
        );
    }
    if !info.top_talkers.is_empty() {
        let talkers_txt: Vec<String> = info
            .top_talkers
            .iter()
            .take(4)
            .map(|(ep, b)| format!("{} ({b}B)", truncate_str(ep, 18)))
            .collect();
        let _ = writeln!(
            svg,
            "<g id=\"net-top-talkers\"><text x=\"40\" y=\"498\" font-family=\"ui-monospace,monospace\" font-size=\"10.5\" fill=\"#38bdf8\">TOP TALKERS: {}</text></g>",
            xml_escape(&talkers_txt.join("  |  "))
        );
    }
    svg.push_str("</g>");

    svg.push_str("<g id=\"net-audit-bar\">");
    let protos: Vec<String> = info
        .protocols
        .iter()
        .take(6)
        .map(|(p, c)| format!("{p}:{c}"))
        .collect();
    let _ = writeln!(
        svg,
        "<text x=\"24\" y=\"536\" font-family=\"ui-monospace,monospace\" font-size=\"10.5\" fill=\"#64748b\">PROTOCOLS: {}</text>",
        xml_escape(&protos.join("  "))
    );
    let _ = writeln!(
        svg,
        "<text x=\"936\" y=\"536\" text-anchor=\"end\" font-family=\"ui-monospace,monospace\" font-size=\"10.5\" fill=\"#94a3b8\">IPS {} | DNS {} | SYN {} | INSECURE {}</text>",
        info.ip_findings,
        info.dns_queries.len(),
        info.tcp_syn_count,
        info.insecure_findings.len()
    );
    svg.push_str("</g></svg>\n");
    svg
}

// ---------------------------------------------------------------------------
// Helpers (IPv4 scanning/masking, host:port splitting, timestamps, escaping)
// ---------------------------------------------------------------------------

fn looks_like_ip(s: &str) -> bool {
    parse_ipv4_bytes(s).is_some() || (s.contains(':') && s.chars().all(|c| c.is_ascii_hexdigit() || c == ':'))
}

fn parse_ipv4_bytes(addr: &str) -> Option<[u8; 4]> {
    let base = addr.split('/').next().unwrap_or(addr);
    let mut parts = base.split('.');
    let oct0 = parts.next()?.parse::<u8>().ok()?;
    let oct1 = parts.next()?.parse::<u8>().ok()?;
    let oct2 = parts.next()?.parse::<u8>().ok()?;
    let oct3 = parts.next()?.parse::<u8>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some([oct0, oct1, oct2, oct3])
}

fn split_host_port(addr: &str) -> (String, Option<u16>) {
    if let Some((h, p)) = addr.rsplit_once(':')
        && let Ok(port) = p.parse::<u16>()
    {
        return (h.to_owned(), Some(port));
    }
    (addr.to_owned(), None)
}

fn count_ipv4_in_str(s: &str) -> usize {
    let (_, hits) = anonymize_ipv4_str(s, 24);
    hits
}

fn anonymize_ipv4_str(s: &str, prefix_bits: u8) -> (String, usize) {
    let mut out = String::with_capacity(s.len());
    let mut hits = 0usize;
    let bytes = s.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if let Some(end) = match_ipv4_at(bytes, i) {
            let ip_str = &s[i..end];
            let octs: Vec<&str> = ip_str.split('.').collect();
            if octs.len() == 4 {
                match prefix_bits {
                    8 => {
                        let _ = write!(out, "{}.x.x.x", octs[0]);
                    }
                    16 => {
                        let _ = write!(out, "{}.{}.x.x", octs[0], octs[1]);
                    }
                    _ => {
                        let _ = write!(out, "{}.{}.{}.x", octs[0], octs[1], octs[2]);
                    }
                }
            }
            hits += 1;
            i = end;
        } else {
            let ch = s[i..].chars().next().unwrap_or(' ');
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    (out, hits)
}

fn match_ipv4_at(bytes: &[u8], start: usize) -> Option<usize> {
    if start > 0 && (bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'.') {
        return None;
    }
    let mut i = start;
    for oct in 0..4 {
        let d_start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() && i - d_start < 3 {
            i += 1;
        }
        if i == d_start {
            return None;
        }
        let val = std::str::from_utf8(&bytes[d_start..i]).ok()?.parse::<u16>().ok()?;
        if val > 255 {
            return None;
        }
        if oct < 3 {
            if i >= bytes.len() || bytes[i] != b'.' {
                return None;
            }
            i += 1;
        }
    }
    if i < bytes.len()
        && (bytes[i].is_ascii_alphanumeric()
            || (bytes[i] == b'.' && bytes.get(i + 1).is_some_and(u8::is_ascii_digit)))
    {
        return None;
    }
    Some(i)
}

fn format_epoch_ms_iso(epoch_ms: i64) -> String {
    let total_secs = epoch_ms.div_euclid(1000);
    let days = total_secs.div_euclid(86_400);
    let rem = total_secs.rem_euclid(86_400);
    let hour = rem / 3600;
    let min = (rem % 3600) / 60;
    let sec = rem % 60;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    format!("{year:04}-{m:02}-{d:02}T{hour:02}:{min:02}:{sec:02}Z")
}

fn csv_cell(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\"").replace(['\r', '\n'], " "))
    } else {
        s.to_owned()
    }
}

fn sanitize_slug(s: &str) -> String {
    let cleaned: String = s
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' })
        .take(36)
        .collect();
    let trimmed = cleaned.trim_matches('_');
    if trimmed.is_empty() {
        "proto".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for (idx, ch) in s.chars().enumerate() {
        if idx >= max_chars {
            out.push_str("...");
            break;
        }
        out.push(ch);
    }
    out
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if c.is_control() && c != '\n' && c != '\t' => {}
            c => out.push(c),
        }
    }
    out
}
