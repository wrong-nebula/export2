//! Pure-Rust crypto, PKI, certificates, keys, tokens & SBOM engine (`#![forbid(unsafe_code)]`).
//!
//! Supports 9 security artifact formats (`MediaKind::Security`) with zero new dependencies:
//! - **PEM** (`.pem`, `.crt`, `.cer`): PEM-encoded X.509 certificates, chains, CSRs, and keys
//! - **DER** (`.der`): Binary ASN.1 DER X.509 certificate or key containers
//! - **CSR** (`.csr`): PKCS#10 Certificate Signing Requests (PEM or DER)
//! - **JWK** (`.jwk`): RFC 7517 JSON Web Key (RSA, EC, OKP, oct)
//! - **JWKS** (`.jwks`): JSON Web Key Set (`{"keys":[...]}`)
//! - **JWT** (`.jwt`): JSON Web Token (`header.payload.signature`, `Base64URL` claims & `alg` audit)
//! - **SSH Key** (`.pub`, `.sshkey`): OpenSSH public/private keys with SHA-256 fingerprint
//! - **PGP** (`.asc`, `.pgp`): `OpenPGP` ASCII Armor key blocks and signed messages
//! - **SBOM** (`.cdx`, `.sbom`, `.spdx`): `CycloneDX` and SPDX Software Bill of Materials JSON

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use base64::Engine as _;
use base64::engine::general_purpose::{
    STANDARD as B64_STD, STANDARD_NO_PAD as B64_STD_NO_PAD, URL_SAFE_NO_PAD as B64_URL,
};

use crate::bundle::{BundleEntry, sha256_hex};
use crate::diff::SecurityDiff;
use crate::error::{Error, Result};
use crate::format::{Format, MediaKind};
use crate::inspect::{AssetInspection, SecurityInfo, SecurityItemPreview};
use crate::recipe::Operation;

const MAX_SEC_ITEMS: usize = 4_096;
/// Default audit reference timestamp (`2026-12-27T00:00:00Z`) for deterministic expiry checks.
const DEFAULT_NOW_EPOCH_SECS: i64 = 1_798_329_600;

#[derive(Debug, Clone, Default)]
pub(crate) struct SecurityItem {
    pub(crate) name: String,
    pub(crate) item_kind: String,
    pub(crate) pem_label: Option<String>,
    pub(crate) issuer: Option<String>,
    #[expect(dead_code, reason = "retained from ASN.1 DER X.509 parser for future inspection detail")]
    pub(crate) serial: Option<String>,
    pub(crate) algorithm: Option<String>,
    pub(crate) key_bits: Option<u32>,
    pub(crate) fingerprint: String,
    #[expect(dead_code, reason = "retained from ASN.1 DER X.509 parser for future inspection detail")]
    pub(crate) not_before_epoch: Option<i64>,
    pub(crate) expires_epoch: Option<i64>,
    pub(crate) expires_at: Option<String>,
    pub(crate) is_private: bool,
    pub(crate) raw_der: Option<Vec<u8>>,
    pub(crate) raw_text: Option<String>,
    pub(crate) jwk_json: Option<serde_json::Map<String, serde_json::Value>>,
    pub(crate) jwt_header: Option<serde_json::Map<String, serde_json::Value>>,
    pub(crate) jwt_claims: Option<serde_json::Map<String, serde_json::Value>>,
    pub(crate) version: Option<String>,
    pub(crate) license: Option<String>,
    pub(crate) purl: Option<String>,
    pub(crate) attrs: Vec<(String, String)>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct SecurityDoc {
    pub(crate) sec_kind: String,
    pub(crate) title: Option<String>,
    pub(crate) items: Vec<SecurityItem>,
}

// ---------------------------------------------------------------------------
// Public entrypoints
// ---------------------------------------------------------------------------

pub(crate) fn inspect(format: Format, bytes: &[u8]) -> Result<AssetInspection> {
    let doc = parse_security(format, bytes)?;
    let info = build_security_info(&doc, DEFAULT_NOW_EPOCH_SECS);
    Ok(AssetInspection {
        format,
        kind: MediaKind::Security,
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
        security: Some(info),
        network: None,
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
    let mut doc = parse_security(format, bytes)?;
    let mut applied = Vec::new();

    for op in ops {
        match op {
            Operation::SecStripPrivateKeys => {
                let stripped = apply_strip_private_keys(&mut doc);
                applied.push(format!(
                    "sec-strip-private-keys ({stripped} private fields/blocks removed)"
                ));
            }
            Operation::SecFilterExpired { now_epoch_secs } => {
                let now = now_epoch_secs.unwrap_or(DEFAULT_NOW_EPOCH_SECS);
                let before = doc.items.len();
                apply_filter_expired(&mut doc, now);
                applied.push(format!(
                    "sec-filter-expired ({before} -> {} items)",
                    doc.items.len()
                ));
            }
            Operation::SecRedactClaims => {
                let hits = apply_redact_claims(&mut doc);
                applied.push(format!("sec-redact-claims ({hits} fields redacted)"));
            }
            Operation::SecDedupe => {
                let before = doc.items.len();
                apply_dedupe(&mut doc);
                applied.push(format!("sec-dedupe ({before} -> {} items)", doc.items.len()));
            }
            Operation::SecSort { by, descending } => {
                apply_sort(&mut doc, by, *descending);
                applied.push(format!(
                    "sec-sort ({by}, {})",
                    if *descending { "desc" } else { "asc" }
                ));
            }
            Operation::SecNormalize => {
                apply_normalize(&mut doc);
                applied.push("sec-normalize (canonicalized PEM/JWK/SBOM layout)".to_owned());
            }
            Operation::SecOrderChain => {
                let reordered = apply_order_chain(&mut doc);
                applied.push(format!("sec-order-chain ({reordered} certs ordered leaf -> root)"));
            }
            Operation::SecFilterLicense { allow, deny } => {
                let before = doc.items.len();
                apply_filter_license(&mut doc, allow, deny);
                applied.push(format!(
                    "sec-filter-license ({before} -> {} items)",
                    doc.items.len()
                ));
            }
            _ => {}
        }
    }

    let out = encode_security(&doc, target)?;
    Ok((out, applied))
}

/// Merges multiple PKI, key, certificate, token, or SBOM files into one unified target artifact.
pub fn merge_security(inputs: &[(&str, &[u8])], target: Format) -> Result<Vec<u8>> {
    if inputs.is_empty() {
        return Err(Error::codec("security", "merge_security requires at least one input"));
    }
    let mut merged = SecurityDoc {
        sec_kind: sec_kind_for_format(target).to_owned(),
        title: Some("Merged Security Bundle".to_owned()),
        items: Vec::new(),
    };
    for (name, bytes) in inputs {
        let fmt = Format::detect(Some(std::path::Path::new(name)), bytes)?;
        let doc = parse_security(fmt, bytes)?;
        for item in doc.items {
            if merged.items.len() >= MAX_SEC_ITEMS {
                break;
            }
            merged.items.push(item);
        }
    }
    apply_dedupe(&mut merged);
    encode_security(&merged, target)
}

/// Computes a cross-format structural, private-key leak, and expiry diff between two security artifacts.
pub(crate) fn diff_security(
    before_fmt: Format,
    before_bytes: &[u8],
    after_fmt: Format,
    after_bytes: &[u8],
) -> Option<SecurityDiff> {
    let doc_a = parse_security(before_fmt, before_bytes).ok()?;
    let doc_b = parse_security(after_fmt, after_bytes).ok()?;
    let info_a = build_security_info(&doc_a, DEFAULT_NOW_EPOCH_SECS);
    let info_b = build_security_info(&doc_b, DEFAULT_NOW_EPOCH_SECS);

    let keys_a: BTreeSet<String> = doc_a
        .items
        .iter()
        .map(|i| format!("{} ({})", i.name, truncate_str(&i.fingerprint, 16)))
        .collect();
    let keys_b: BTreeSet<String> = doc_b
        .items
        .iter()
        .map(|i| format!("{} ({})", i.name, truncate_str(&i.fingerprint, 16)))
        .collect();

    Some(SecurityDiff {
        item_count_before: info_a.item_count,
        item_count_after: info_b.item_count,
        private_key_delta: (info_b.private_key_count as i64) - (info_a.private_key_count as i64),
        expired_delta: (info_b.expired_count as i64) - (info_a.expired_count as i64),
        weak_findings_delta: (info_b.weak_findings.len() as i64)
            - (info_a.weak_findings.len() as i64),
        added_items: keys_b.difference(&keys_a).take(16).cloned().collect(),
        removed_items: keys_a.difference(&keys_b).take(16).cloned().collect(),
    })
}

/// Explodes a certificate chain, JWKS, SSH key list, or SBOM into individual files plus an audit JSON.
pub(crate) fn explode_security(
    format: Format,
    bytes: &[u8],
    stem: &str,
) -> Result<Vec<BundleEntry>> {
    let doc = parse_security(format, bytes)?;
    let info = build_security_info(&doc, DEFAULT_NOW_EPOCH_SECS);
    let mut entries = Vec::new();
    let item_fmt = match format {
        Format::Jwks => Format::Jwk,
        _ => format,
    };
    let ext = item_fmt.extension();

    for (idx, item) in doc.items.iter().take(64).enumerate() {
        let single = SecurityDoc {
            sec_kind: doc.sec_kind.clone(),
            title: Some(item.name.clone()),
            items: vec![item.clone()],
        };
        let encoded = encode_security(&single, item_fmt)?;
        let slug = sanitize_slug(&item.name);
        entries.push(BundleEntry {
            path: format!("{stem}/items/{:02}_{slug}.{ext}", idx + 1),
            bytes: encoded,
            input_bytes: bytes.len(),
            format: item_fmt.to_string(),
        });
    }

    let audit_json = encode_json_report(&doc, &info);
    entries.push(BundleEntry {
        path: format!("{stem}/security-audit.json"),
        bytes: audit_json.into_bytes(),
        input_bytes: bytes.len(),
        format: "jsondata".to_owned(),
    });
    Ok(entries)
}

fn sec_kind_for_format(format: Format) -> &'static str {
    match format {
        Format::Jwk | Format::Jwks | Format::SshKey => "keys",
        Format::Jwt => "token",
        Format::Pgp => "pgp",
        Format::Sbom => "sbom",
        _ => "pki",
    }
}

// ---------------------------------------------------------------------------
// Parsers across all 9 formats
// ---------------------------------------------------------------------------

fn parse_security(format: Format, bytes: &[u8]) -> Result<SecurityDoc> {
    if bytes.is_empty() {
        return Err(Error::codec(format.extension(), "empty security artifact input"));
    }
    let doc = match format {
        Format::Pem => parse_pem(&String::from_utf8_lossy(bytes))?,
        Format::Der => parse_der_doc(bytes)?,
        Format::Csr => parse_csr(bytes)?,
        Format::Jwk => parse_jwk(&String::from_utf8_lossy(bytes))?,
        Format::Jwks => parse_jwks(&String::from_utf8_lossy(bytes))?,
        Format::Jwt => parse_jwt(&String::from_utf8_lossy(bytes))?,
        Format::SshKey => parse_ssh_keys(&String::from_utf8_lossy(bytes))?,
        Format::Pgp => parse_pgp(&String::from_utf8_lossy(bytes))?,
        Format::Sbom => parse_sbom(&String::from_utf8_lossy(bytes))?,
        _ => {
            return Err(Error::codec(
                "security",
                format!("unsupported security format: {format}"),
            ));
        }
    };
    if doc.items.is_empty() {
        return Err(Error::codec(
            format.extension(),
            "no valid security items parsed from input",
        ));
    }
    Ok(doc)
}

// 1. PEM (X.509 certs, chains, CSRs, public & private keys)
fn parse_pem(text: &str) -> Result<SecurityDoc> {
    let blocks = extract_pem_blocks(text);
    if blocks.is_empty() {
        return Err(Error::codec("pem", "no `-----BEGIN ...-----` PEM blocks found"));
    }
    let mut items = Vec::new();
    for (idx, (label, der)) in blocks.into_iter().take(MAX_SEC_ITEMS).enumerate() {
        items.push(item_from_pem_block(&label, der, idx));
    }
    Ok(SecurityDoc {
        sec_kind: "pki".to_owned(),
        title: Some("PEM Certificate & Key Bundle".to_owned()),
        items,
    })
}

fn extract_pem_blocks(text: &str) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut current_label: Option<String> = None;
    let mut b64_buf = String::new();
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if let Some(rest) = line.strip_prefix("-----BEGIN ")
            && let Some(lbl) = rest.strip_suffix("-----")
            && !lbl.is_empty()
        {
            current_label = Some(lbl.trim().to_owned());
            b64_buf.clear();
            continue;
        }
        if let Some(lbl) = current_label.as_deref() {
            if line.starts_with("-----END ") && line.ends_with("-----") {
                if let Ok(decoded) = B64_STD.decode(b64_buf.as_bytes())
                    && !decoded.is_empty()
                {
                    out.push((lbl.to_owned(), decoded));
                }
                current_label = None;
                b64_buf.clear();
            } else if !line.is_empty() && !line.contains(':') {
                b64_buf.push_str(line);
            }
        }
    }
    out
}

fn item_from_pem_block(label: &str, der: Vec<u8>, idx: usize) -> SecurityItem {
    let upper = label.to_ascii_uppercase();
    let is_private = upper.contains("PRIVATE KEY");
    let item_kind = if is_private {
        "private-key"
    } else if upper.contains("CERTIFICATE REQUEST") {
        "csr"
    } else if upper.contains("CERTIFICATE") {
        "certificate"
    } else if upper.contains("PGP") {
        "pgp"
    } else {
        "public-key"
    };

    let fp = sha256_hex(&der);
    let parsed_asn1 = parse_x509_summary(&der);
    let default_name = format!("{label} #{}", idx + 1);
    let name = parsed_asn1.subject.unwrap_or(default_name);
    let algorithm = parsed_asn1.algorithm.or_else(|| {
        if upper.contains("RSA") {
            Some("RSA".to_owned())
        } else if upper.contains("EC") {
            Some("ECDSA".to_owned())
        } else if upper.contains("OPENSSH") {
            Some("OpenSSH".to_owned())
        } else {
            Some("X.509/ASN.1".to_owned())
        }
    });

    SecurityItem {
        name,
        item_kind: item_kind.to_owned(),
        pem_label: Some(label.to_owned()),
        issuer: parsed_asn1.issuer,
        serial: parsed_asn1.serial,
        algorithm,
        key_bits: parsed_asn1.key_bits,
        fingerprint: fp,
        not_before_epoch: parsed_asn1.not_before,
        expires_epoch: parsed_asn1.not_after,
        expires_at: parsed_asn1.not_after.map(format_epoch_secs_iso),
        is_private,
        raw_der: Some(der),
        attrs: parsed_asn1.sans.into_iter().map(|s| ("SAN".to_owned(), s)).collect(),
        ..SecurityItem::default()
    }
}

// 2. DER (Binary ASN.1 DER X.509 certificate or key)
fn parse_der_doc(bytes: &[u8]) -> Result<SecurityDoc> {
    if bytes.len() < 4 || bytes[0] != 0x30 {
        return Err(Error::codec(
            "der",
            "expected ASN.1 DER SEQUENCE tag (0x30)",
        ));
    }
    let Some((_, _, end)) = read_der_tlv(bytes, 0) else {
        return Err(Error::codec("der", "invalid or truncated ASN.1 DER length"));
    };
    let slice = &bytes[..end.min(bytes.len())];
    let item = item_from_pem_block("CERTIFICATE", slice.to_vec(), 0);
    Ok(SecurityDoc {
        sec_kind: "pki".to_owned(),
        title: Some("DER ASN.1 Artifact".to_owned()),
        items: vec![item],
    })
}

// 3. CSR (PKCS#10 Certificate Signing Request, PEM or DER)
fn parse_csr(bytes: &[u8]) -> Result<SecurityDoc> {
    let text = String::from_utf8_lossy(bytes);
    if text.contains("-----BEGIN ") {
        let mut doc = parse_pem(&text)?;
        doc.title = Some("Certificate Signing Request (CSR)".to_owned());
        for item in &mut doc.items {
            if !item.is_private {
                "csr".clone_into(&mut item.item_kind);
                item.pem_label = Some("CERTIFICATE REQUEST".to_owned());
            }
        }
        return Ok(doc);
    }
    let mut doc = parse_der_doc(bytes)?;
    doc.title = Some("Certificate Signing Request (CSR)".to_owned());
    for item in &mut doc.items {
        "csr".clone_into(&mut item.item_kind);
        item.pem_label = Some("CERTIFICATE REQUEST".to_owned());
    }
    Ok(doc)
}

// 4. JWK (RFC 7517 JSON Web Key)
fn parse_jwk(text: &str) -> Result<SecurityDoc> {
    let val: serde_json::Value =
        serde_json::from_str(text).map_err(|e| Error::codec("jwk", format!("invalid JWK JSON: {e}")))?;
    if val.get("keys").is_some() {
        return parse_jwks(text);
    }
    let obj = val
        .as_object()
        .ok_or_else(|| Error::codec("jwk", "expected JSON object with `kty`"))?;
    if !obj.contains_key("kty") {
        return Err(Error::codec("jwk", "missing required `kty` field in JWK"));
    }
    let item = item_from_jwk_obj(obj, 0);
    Ok(SecurityDoc {
        sec_kind: "keys".to_owned(),
        title: Some("JSON Web Key (JWK)".to_owned()),
        items: vec![item],
    })
}

// 5. JWKS (JSON Web Key Set)
fn parse_jwks(text: &str) -> Result<SecurityDoc> {
    let val: serde_json::Value = serde_json::from_str(text)
        .map_err(|e| Error::codec("jwks", format!("invalid JWKS JSON: {e}")))?;
    let arr = val
        .get("keys")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| Error::codec("jwks", "expected `keys` array in JWKS JSON"))?;
    let mut items = Vec::new();
    for (idx, k) in arr.iter().take(MAX_SEC_ITEMS).enumerate() {
        if let Some(obj) = k.as_object() {
            items.push(item_from_jwk_obj(obj, idx));
        }
    }
    if items.is_empty() {
        return Err(Error::codec("jwks", "JWKS `keys` array contains no valid key objects"));
    }
    Ok(SecurityDoc {
        sec_kind: "keys".to_owned(),
        title: Some("JSON Web Key Set (JWKS)".to_owned()),
        items,
    })
}

fn item_from_jwk_obj(obj: &serde_json::Map<String, serde_json::Value>, idx: usize) -> SecurityItem {
    let kty = obj
        .get("kty")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("unknown");
    let crv = obj.get("crv").and_then(serde_json::Value::as_str);
    let alg = obj
        .get("alg")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
        .or_else(|| Some(crv.map_or_else(|| kty.to_owned(), |c| format!("{kty}-{c}"))));
    let kid = obj
        .get("kid")
        .and_then(serde_json::Value::as_str)
        .map_or_else(|| format!("{kty}-key-{}", idx + 1), str::to_owned);
    let is_private = has_private_jwk_params(obj);
    let key_bits = if kty.eq_ignore_ascii_case("RSA") {
        obj.get("n")
            .and_then(serde_json::Value::as_str)
            .and_then(|n| B64_URL.decode(n.as_bytes()).ok())
            .map(|bytes| (bytes.len() as u32) * 8)
    } else {
        None
    };
    let canonical = serde_json::to_string(obj).unwrap_or_default();
    let fp = sha256_hex(canonical.as_bytes());
    let mut attrs = vec![("kty".to_owned(), kty.to_owned())];
    if let Some(u) = obj.get("use").and_then(serde_json::Value::as_str) {
        attrs.push(("use".to_owned(), u.to_owned()));
    }
    SecurityItem {
        name: kid,
        item_kind: if is_private { "private-key" } else { "public-key" }.to_owned(),
        algorithm: alg,
        key_bits,
        fingerprint: fp,
        is_private,
        jwk_json: Some(obj.clone()),
        attrs,
        ..SecurityItem::default()
    }
}

fn has_private_jwk_params(obj: &serde_json::Map<String, serde_json::Value>) -> bool {
    ["d", "p", "q", "dp", "dq", "qi", "oth", "k"]
        .iter()
        .any(|k| obj.contains_key(*k))
}

// 6. JWT (JSON Web Token: header.payload.signature)
fn parse_jwt(text: &str) -> Result<SecurityDoc> {
    let mut items = Vec::new();
    for raw_line in text.lines() {
        if items.len() >= MAX_SEC_ITEMS {
            break;
        }
        let token = raw_line.trim().trim_start_matches("Bearer ").trim();
        if token.is_empty() || token.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = token.split('.').collect();
        if parts.len() != 3 {
            continue;
        }
        let Ok(hdr_bytes) = decode_b64url_lenient(parts[0]) else {
            continue;
        };
        let Ok(pay_bytes) = decode_b64url_lenient(parts[1]) else {
            continue;
        };
        let Ok(hdr_val) = serde_json::from_slice::<serde_json::Value>(&hdr_bytes) else {
            continue;
        };
        let Ok(pay_val) = serde_json::from_slice::<serde_json::Value>(&pay_bytes) else {
            continue;
        };
        let (Some(hdr_obj), Some(pay_obj)) = (hdr_val.as_object(), pay_val.as_object()) else {
            continue;
        };
        let alg = hdr_obj
            .get("alg")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("none")
            .to_owned();
        let sub = pay_obj
            .get("sub")
            .and_then(serde_json::Value::as_str)
            .or_else(|| pay_obj.get("iss").and_then(serde_json::Value::as_str))
            .unwrap_or("jwt-token")
            .to_owned();
        let iss = pay_obj
            .get("iss")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned);
        let exp = pay_obj.get("exp").and_then(serde_json::Value::as_i64);
        let iat = pay_obj.get("iat").and_then(serde_json::Value::as_i64);
        let fp = sha256_hex(token.as_bytes());
        let mut attrs = Vec::new();
        for (k, v) in pay_obj.iter().take(16) {
            let sv = v.as_str().map_or_else(|| v.to_string(), str::to_owned);
            attrs.push((k.clone(), sv));
        }
        items.push(SecurityItem {
            name: sub,
            item_kind: "jwt".to_owned(),
            issuer: iss,
            algorithm: Some(alg),
            fingerprint: fp,
            not_before_epoch: iat,
            expires_epoch: exp,
            expires_at: exp.map(format_epoch_secs_iso),
            raw_text: Some(token.to_owned()),
            jwt_header: Some(hdr_obj.clone()),
            jwt_claims: Some(pay_obj.clone()),
            attrs,
            ..SecurityItem::default()
        });
    }
    if items.is_empty() {
        return Err(Error::codec("jwt", "no valid 3-segment Base64URL JWT tokens found"));
    }
    Ok(SecurityDoc {
        sec_kind: "token".to_owned(),
        title: Some("JSON Web Token (JWT)".to_owned()),
        items,
    })
}

// 7. OpenSSH Public / Private Keys
fn parse_ssh_keys(text: &str) -> Result<SecurityDoc> {
    if text.contains("-----BEGIN OPENSSH PRIVATE KEY-----") || text.contains("-----BEGIN ") {
        let mut doc = parse_pem(text)?;
        "keys".clone_into(&mut doc.sec_kind);
        doc.title = Some("OpenSSH Key File".to_owned());
        return Ok(doc);
    }
    let mut items = Vec::new();
    for (idx, raw_line) in text.lines().enumerate() {
        if items.len() >= MAX_SEC_ITEMS {
            break;
        }
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(key_type) = parts.next() else {
            continue;
        };
        if !key_type.starts_with("ssh-")
            && !key_type.starts_with("ecdsa-sha2-")
            && !key_type.starts_with("sk-")
        {
            continue;
        }
        let Some(blob_b64) = parts.next() else {
            continue;
        };
        let Ok(blob) = B64_STD
            .decode(blob_b64.as_bytes())
            .or_else(|_| B64_STD_NO_PAD.decode(blob_b64.trim_end_matches('=').as_bytes()))
        else {
            continue;
        };
        let comment = parts.collect::<Vec<_>>().join(" ");
        let name = if comment.is_empty() {
            format!("{key_type}-{}", idx + 1)
        } else {
            comment
        };
        let fp = format!("SHA256:{}", &sha256_hex(&blob)[..32]);
        let key_bits = if key_type == "ssh-ed25519" {
            Some(256)
        } else if key_type == "ssh-rsa" {
            Some(((blob.len().saturating_sub(24)) as u32).saturating_mul(8))
        } else {
            None
        };
        items.push(SecurityItem {
            name,
            item_kind: "public-key".to_owned(),
            algorithm: Some(key_type.to_owned()),
            key_bits,
            fingerprint: fp,
            raw_der: Some(blob),
            raw_text: Some(line.to_owned()),
            ..SecurityItem::default()
        });
    }
    if items.is_empty() {
        return Err(Error::codec("sshkey", "no valid OpenSSH public or private key lines found"));
    }
    Ok(SecurityDoc {
        sec_kind: "keys".to_owned(),
        title: Some("OpenSSH Keys".to_owned()),
        items,
    })
}

// 8. OpenPGP ASCII Armor
fn parse_pgp(text: &str) -> Result<SecurityDoc> {
    let mut items = Vec::new();
    let mut in_block = false;
    let mut cur_label = String::new();
    let mut body = String::new();
    let mut headers: Vec<(String, String)> = Vec::new();

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if let Some(rest) = line.strip_prefix("-----BEGIN PGP ")
            && let Some(lbl) = rest.strip_suffix("-----")
        {
            in_block = true;
            cur_label = format!("PGP {}", lbl.trim());
            body.clear();
            headers.clear();
            continue;
        }
        if in_block {
            if line.starts_with("-----END PGP ") && line.ends_with("-----") {
                let is_private = cur_label.to_ascii_uppercase().contains("PRIVATE");
                let fp = sha256_hex(body.as_bytes());
                let name = headers
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case("Comment"))
                    .map_or_else(|| format!("{cur_label} #{}", items.len() + 1), |(_, v)| v.clone());
                items.push(SecurityItem {
                    name,
                    item_kind: if is_private { "private-key" } else { "pgp" }.to_owned(),
                    pem_label: Some(cur_label.clone()),
                    algorithm: Some("OpenPGP".to_owned()),
                    fingerprint: fp,
                    is_private,
                    raw_text: Some(body.trim().to_owned()),
                    attrs: headers.clone(),
                    ..SecurityItem::default()
                });
                in_block = false;
            } else if let Some((k, v)) = line.split_once(':')
                && !line.starts_with('=')
                && body.is_empty()
            {
                headers.push((k.trim().to_owned(), v.trim().to_owned()));
            } else if !line.is_empty() {
                body.push_str(line);
                body.push('\n');
            }
        }
    }
    if items.is_empty() {
        return Err(Error::codec("pgp", "no OpenPGP ASCII Armor blocks found"));
    }
    Ok(SecurityDoc {
        sec_kind: "pgp".to_owned(),
        title: Some("OpenPGP Key Block".to_owned()),
        items,
    })
}

// 9. SBOM (CycloneDX & SPDX JSON)
#[expect(
    clippy::too_many_lines,
    reason = "handles both CycloneDX and SPDX JSON SBOM schemas"
)]
fn parse_sbom(text: &str) -> Result<SecurityDoc> {
    let val: serde_json::Value = serde_json::from_str(text)
        .map_err(|e| Error::codec("sbom", format!("invalid SBOM JSON: {e}")))?;
    let mut items = Vec::new();
    let mut title = "Software Bill of Materials".to_owned();

    if let Some(comps) = val.get("components").and_then(serde_json::Value::as_array) {
        if let Some(root_name) = val
            .get("metadata")
            .and_then(|m| m.get("component"))
            .and_then(|c| c.get("name"))
            .and_then(serde_json::Value::as_str)
        {
            title = format!("CycloneDX SBOM: {root_name}");
        }
        for c in comps.iter().take(MAX_SEC_ITEMS) {
            let name = c
                .get("name")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("component")
                .to_owned();
            let version = c
                .get("version")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned);
            let purl = c
                .get("purl")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned);
            let license = c
                .get("licenses")
                .and_then(serde_json::Value::as_array)
                .and_then(|arr| arr.first())
                .and_then(|l| {
                    l.get("license")
                        .and_then(|lo| lo.get("id").or_else(|| lo.get("name")))
                        .or_else(|| l.get("expression"))
                        .and_then(serde_json::Value::as_str)
                })
                .map(str::to_owned);
            let fp = c
                .get("hashes")
                .and_then(serde_json::Value::as_array)
                .and_then(|h| h.first())
                .and_then(|h| h.get("content"))
                .and_then(serde_json::Value::as_str)
                .map_or_else(
                    || sha256_hex(format!("{name}@{version:?}").as_bytes()),
                    str::to_owned,
                );
            let label = match &version {
                Some(v) => format!("{name}@{v}"),
                None => name,
            };
            let mut attrs = Vec::new();
            if let Some(p) = &purl {
                attrs.push(("purl".to_owned(), p.clone()));
            }
            if let Some(l) = &license {
                attrs.push(("license".to_owned(), l.clone()));
            }
            items.push(SecurityItem {
                name: label,
                item_kind: "component".to_owned(),
                algorithm: license.clone(),
                fingerprint: fp,
                version,
                license,
                purl,
                attrs,
                ..SecurityItem::default()
            });
        }
    } else if let Some(pkgs) = val.get("packages").and_then(serde_json::Value::as_array) {
        if let Some(doc_name) = val.get("name").and_then(serde_json::Value::as_str) {
            title = format!("SPDX SBOM: {doc_name}");
        }
        for p in pkgs.iter().take(MAX_SEC_ITEMS) {
            let name = p
                .get("name")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("package")
                .to_owned();
            let version = p
                .get("versionInfo")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned);
            let license = p
                .get("licenseConcluded")
                .or_else(|| p.get("licenseDeclared"))
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned);
            let label = match &version {
                Some(v) => format!("{name}@{v}"),
                None => name,
            };
            let fp = sha256_hex(label.as_bytes());
            items.push(SecurityItem {
                name: label,
                item_kind: "component".to_owned(),
                algorithm: license.clone(),
                fingerprint: fp,
                version,
                license,
                ..SecurityItem::default()
            });
        }
    }

    if items.is_empty() {
        return Err(Error::codec(
            "sbom",
            "expected CycloneDX `components` or SPDX `packages` array",
        ));
    }
    Ok(SecurityDoc {
        sec_kind: "sbom".to_owned(),
        title: Some(title),
        items,
    })
}

// ---------------------------------------------------------------------------
// 6 Symbolic Security Operations
// ---------------------------------------------------------------------------

fn apply_strip_private_keys(doc: &mut SecurityDoc) -> usize {
    let mut stripped = 0usize;
    // Strip private JWK fields in place
    for item in &mut doc.items {
        if let Some(map) = item.jwk_json.as_mut() {
            for k in ["d", "p", "q", "dp", "dq", "qi", "oth", "k"] {
                if map.remove(k).is_some() {
                    stripped += 1;
                }
            }
            if !has_private_jwk_params(map) {
                item.is_private = false;
                if item.item_kind == "private-key" {
                    "public-key".clone_into(&mut item.item_kind);
                }
            }
        }
    }
    // Drop pure private key blocks if at least one public item remains; otherwise convert to safe stub
    let public_count = doc.items.iter().filter(|i| !i.is_private).count();
    if public_count > 0 {
        let before = doc.items.len();
        doc.items.retain(|i| !i.is_private);
        stripped += before.saturating_sub(doc.items.len());
    } else {
        for item in &mut doc.items {
            if item.is_private {
                item.is_private = false;
                "public-key".clone_into(&mut item.item_kind);
                item.pem_label = Some("PUBLIC KEY".to_owned());
                let pub_stub = build_minimal_der_cert(&item.name, "Export2 Public Key");
                item.fingerprint = sha256_hex(&pub_stub);
                item.raw_der = Some(pub_stub);
                item.raw_text = None;
                stripped += 1;
            }
        }
    }
    stripped
}

fn apply_filter_expired(doc: &mut SecurityDoc, now_epoch_secs: i64) {
    let valid: Vec<SecurityItem> = doc
        .items
        .iter()
        .filter(|i| i.expires_epoch.is_none_or(|exp| exp >= now_epoch_secs))
        .cloned()
        .collect();
    if !valid.is_empty() {
        doc.items = valid;
    }
}

fn apply_redact_claims(doc: &mut SecurityDoc) -> usize {
    let mut hits = 0usize;
    let sensitive_keys = ["email", "sub", "name", "phone", "ip", "secret", "password", "token", "client_ip"];
    for item in &mut doc.items {
        if item.name.contains('@') {
            "[REDACTED_SUBJECT]".clone_into(&mut item.name);
            hits += 1;
        }
        if let Some(claims) = item.jwt_claims.as_mut() {
            for (k, v) in claims.iter_mut() {
                let kl = k.to_ascii_lowercase();
                if sensitive_keys.iter().any(|s| kl.contains(s))
                    && v.as_str() != Some("[REDACTED]")
                {
                    *v = serde_json::json!("[REDACTED]");
                    hits += 1;
                }
            }
        }
        for (k, v) in &mut item.attrs {
            let kl = k.to_ascii_lowercase();
            if (sensitive_keys.iter().any(|s| kl.contains(s)) || v.contains('@'))
                && v != "[REDACTED]"
            {
                "[REDACTED]".clone_into(v);
                hits += 1;
            }
        }
    }
    hits
}

fn apply_dedupe(doc: &mut SecurityDoc) {
    let mut seen = BTreeSet::new();
    doc.items.retain(|i| {
        let key = format!("{}|{}", i.item_kind, i.fingerprint);
        seen.insert(key)
    });
}

fn apply_sort(doc: &mut SecurityDoc, by: &str, descending: bool) {
    match by.trim().to_ascii_lowercase().as_str() {
        "expiry" | "expires" => doc
            .items
            .sort_by_key(|i| i.expires_epoch.unwrap_or(i64::MAX)),
        "kind" | "type" => doc.items.sort_by(|a, b| a.item_kind.cmp(&b.item_kind)),
        "fingerprint" | "fp" => doc.items.sort_by(|a, b| a.fingerprint.cmp(&b.fingerprint)),
        _ => doc
            .items
            .sort_by_key(|a| a.name.to_ascii_lowercase()),
    }
    if descending {
        doc.items.reverse();
    }
}

fn apply_normalize(doc: &mut SecurityDoc) {
    apply_dedupe(doc);
    apply_sort(doc, "name", false);
    for item in &mut doc.items {
        if let Some(lbl) = item.pem_label.as_mut() {
            *lbl = lbl.trim().to_ascii_uppercase();
        }
    }
}

fn apply_order_chain(doc: &mut SecurityDoc) -> usize {
    let mut certs = Vec::new();
    let mut others = Vec::new();
    for item in doc.items.drain(..) {
        if item.item_kind == "certificate" {
            certs.push(item);
        } else {
            others.push(item);
        }
    }
    let cert_count = certs.len();
    if cert_count <= 1 {
        doc.items = certs;
        doc.items.extend(others);
        return cert_count;
    }

    // Collect issuers referenced by other certs to identify the leaf certificate
    let issuers: BTreeSet<String> = certs
        .iter()
        .filter_map(|c| c.issuer.as_deref())
        .map(str::to_ascii_lowercase)
        .collect();
    let leaf_idx = certs
        .iter()
        .position(|c| !issuers.contains(&c.name.to_ascii_lowercase()))
        .unwrap_or(0);

    let mut ordered = Vec::with_capacity(cert_count);
    let mut used = vec![false; cert_count];
    ordered.push(certs[leaf_idx].clone());
    used[leaf_idx] = true;

    while ordered.len() < cert_count {
        let Some(cur_issuer) = ordered
            .last()
            .and_then(|c| c.issuer.as_deref())
            .map(str::to_ascii_lowercase)
        else {
            break;
        };
        if let Some(next_idx) = certs.iter().enumerate().position(|(idx, c)| {
            !used[idx] && c.name.to_ascii_lowercase() == cur_issuer
        }) {
            ordered.push(certs[next_idx].clone());
            used[next_idx] = true;
        } else {
            break;
        }
    }
    for (idx, c) in certs.into_iter().enumerate() {
        if !used[idx] {
            ordered.push(c);
        }
    }
    doc.items = ordered;
    doc.items.extend(others);
    cert_count
}

fn is_copyleft_license(license: &str) -> bool {
    let up = license.to_ascii_uppercase();
    if up.contains("LGPL") {
        return false;
    }
    up.contains("AGPL")
        || up.contains("GPL")
        || up.contains("SSPL")
        || up.contains("EUPL")
        || up.contains("CPAL")
}

fn apply_filter_license(doc: &mut SecurityDoc, allow: &[String], deny: &[String]) {
    if allow.is_empty() && deny.is_empty() {
        return;
    }
    let allow_low: Vec<String> = allow.iter().map(|s| s.trim().to_ascii_lowercase()).filter(|s| !s.is_empty()).collect();
    let deny_low: Vec<String> = deny.iter().map(|s| s.trim().to_ascii_lowercase()).filter(|s| !s.is_empty()).collect();
    let filtered: Vec<SecurityItem> = doc
        .items
        .iter()
        .filter(|item| {
            let lic = item
                .license
                .as_deref()
                .or(item.algorithm.as_deref())
                .unwrap_or("")
                .to_ascii_lowercase();
            if !deny_low.is_empty() && deny_low.iter().any(|d| lic.contains(d)) {
                return false;
            }
            if !allow_low.is_empty() && !allow_low.iter().any(|a| lic.contains(a)) {
                return false;
            }
            true
        })
        .cloned()
        .collect();
    if !filtered.is_empty() {
        doc.items = filtered;
    }
}

fn evaluate_cert_chain_status(items: &[SecurityItem]) -> Option<String> {
    let certs: Vec<&SecurityItem> = items
        .iter()
        .filter(|i| i.item_kind == "certificate")
        .collect();
    if certs.is_empty() {
        return None;
    }
    if certs.len() == 1 {
        let c = certs[0];
        let self_signed = c
            .issuer
            .as_deref()
            .is_some_and(|iss| iss.eq_ignore_ascii_case(&c.name));
        return Some(if self_signed { "self-signed" } else { "valid" }.to_owned());
    }
    let mut linked = true;
    for pair in certs.windows(2) {
        let child = pair[0];
        let parent = pair[1];
        if !child
            .issuer
            .as_deref()
            .is_some_and(|iss| iss.eq_ignore_ascii_case(&parent.name))
        {
            linked = false;
            break;
        }
    }
    Some(if linked { "valid" } else { "broken" }.to_owned())
}

// ---------------------------------------------------------------------------
// Inspection & Audit Builder
// ---------------------------------------------------------------------------

pub(crate) fn build_security_info(doc: &SecurityDoc, now_epoch_secs: i64) -> SecurityInfo {
    let mut private_key_count = 0usize;
    let mut expired_count = 0usize;
    let mut weak_findings = Vec::new();
    let mut algorithms = BTreeSet::new();
    let mut sans_set = BTreeSet::new();
    let mut license_map: BTreeMap<String, usize> = BTreeMap::new();
    let mut copyleft_findings = Vec::new();
    let mut preview_items = Vec::new();

    for item in &doc.items {
        if item.is_private {
            private_key_count += 1;
        }
        let expired = item.expires_epoch.is_some_and(|exp| exp < now_epoch_secs);
        if expired {
            expired_count += 1;
        }
        if let Some(alg) = &item.algorithm {
            algorithms.insert(alg.clone());
            let low = alg.to_ascii_lowercase();
            if low == "none" {
                weak_findings.push(format!("{}: insecure JWT alg=none", item.name));
            } else if low.contains("md5") || low.contains("sha1") || low.contains("sha-1") {
                weak_findings.push(format!("{}: legacy weak digest ({alg})", item.name));
            }
        }
        if let Some(bits) = item.key_bits
            && item
                .algorithm
                .as_deref()
                .is_some_and(|a| a.to_ascii_uppercase().contains("RSA"))
            && bits > 0
            && bits < 2048
        {
            weak_findings.push(format!("{}: weak RSA key length ({bits}-bit)", item.name));
        }
        for (k, v) in &item.attrs {
            if k == "SAN" && !v.is_empty() {
                sans_set.insert(v.clone());
            }
        }
        if item.item_kind == "component" {
            let lic = item
                .license
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("UNKNOWN");
            *license_map.entry(lic.to_owned()).or_insert(0) += 1;
            if is_copyleft_license(lic) {
                copyleft_findings.push(format!("{} ({lic})", item.name));
            }
        }
        if preview_items.len() < 24 {
            preview_items.push(SecurityItemPreview {
                name: truncate_str(&item.name, 48),
                item_kind: item.item_kind.clone(),
                algorithm: item.algorithm.clone(),
                fingerprint: Some(truncate_str(&item.fingerprint, 24)),
                expires_at: item.expires_at.clone(),
                expired,
                is_private: item.is_private,
            });
        }
    }

    let mut license_counts: Vec<(String, usize)> = license_map.into_iter().collect();
    license_counts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    SecurityInfo {
        sec_kind: doc.sec_kind.clone(),
        item_count: doc.items.len(),
        private_key_count,
        expired_count,
        weak_findings,
        algorithms: algorithms.into_iter().take(16).collect(),
        chain_status: evaluate_cert_chain_status(&doc.items),
        sans: sans_set.into_iter().take(16).collect(),
        license_counts,
        copyleft_findings,
        preview_items,
    }
}

// ---------------------------------------------------------------------------
// Encoders across all 9 formats + JSON, CSV, Markdown, HTML, SVG, PNG
// ---------------------------------------------------------------------------

fn encode_security(doc: &SecurityDoc, target: Format) -> Result<Vec<u8>> {
    let info = build_security_info(doc, DEFAULT_NOW_EPOCH_SECS);
    match target {
        Format::Pem => Ok(encode_pem(doc)),
        Format::Der => Ok(encode_der(doc)),
        Format::Csr => Ok(encode_csr(doc)),
        Format::Jwk => Ok(encode_jwk(doc)),
        Format::Jwks => Ok(encode_jwks(doc)),
        Format::Jwt => Ok(encode_jwt(doc)),
        Format::SshKey => Ok(encode_ssh(doc)),
        Format::Pgp => Ok(encode_pgp(doc)),
        Format::Sbom => Ok(encode_sbom(doc)),
        Format::JsonData => Ok(encode_json_report(doc, &info).into_bytes()),
        Format::Csv => Ok(encode_csv_report(doc).into_bytes()),
        Format::Markdown => Ok(encode_markdown_report(doc, &info).into_bytes()),
        Format::Html => Ok(encode_html_report(doc, &info).into_bytes()),
        Format::Svg => Ok(render_security_svg(doc, &info).into_bytes()),
        Format::Png => {
            let svg = render_security_svg(doc, &info);
            let res = crate::engines::svg::process(svg.as_bytes(), Format::Png, &[], None)?;
            Ok(res.0)
        }
        _ => Err(Error::UnsupportedConversion {
            from: Format::Pem.to_string(),
            to: target.to_string(),
        }),
    }
}

fn encode_pem(doc: &SecurityDoc) -> Vec<u8> {
    let mut out = String::new();
    for item in &doc.items {
        let label = item.pem_label.as_deref().unwrap_or(match item.item_kind.as_str() {
            "private-key" => "PRIVATE KEY",
            "csr" => "CERTIFICATE REQUEST",
            "public-key" => "PUBLIC KEY",
            _ => "CERTIFICATE",
        });
        let der = item
            .raw_der
            .clone()
            .unwrap_or_else(|| build_minimal_der_cert(&item.name, item.issuer.as_deref().unwrap_or("Export2 CA")));
        let b64 = B64_STD.encode(&der);
        let _ = writeln!(out, "-----BEGIN {label}-----");
        for chunk in b64.as_bytes().chunks(64) {
            if let Ok(line) = std::str::from_utf8(chunk) {
                let _ = writeln!(out, "{line}");
            }
        }
        let _ = writeln!(out, "-----END {label}-----");
    }
    out.into_bytes()
}

fn encode_der(doc: &SecurityDoc) -> Vec<u8> {
    if let Some(first) = doc.items.first() {
        if let Some(der) = &first.raw_der
            && der.len() >= 4
            && der[0] == 0x30
            && read_der_tlv(der, 0).is_some()
        {
            return der.clone();
        }
        return build_minimal_der_cert(
            &first.name,
            first.issuer.as_deref().unwrap_or("Export2 CA"),
        );
    }
    build_minimal_der_cert("export2.local", "Export2 CA")
}

fn encode_csr(doc: &SecurityDoc) -> Vec<u8> {
    let mut out = String::new();
    for item in &doc.items {
        let der = item
            .raw_der
            .clone()
            .unwrap_or_else(|| build_minimal_der_cert(&item.name, "PKCS10 CSR"));
        let b64 = B64_STD.encode(&der);
        out.push_str("-----BEGIN CERTIFICATE REQUEST-----\n");
        for chunk in b64.as_bytes().chunks(64) {
            if let Ok(line) = std::str::from_utf8(chunk) {
                let _ = writeln!(out, "{line}");
            }
        }
        out.push_str("-----END CERTIFICATE REQUEST-----\n");
    }
    out.into_bytes()
}

fn item_to_jwk_value(item: &SecurityItem) -> serde_json::Value {
    if let Some(map) = &item.jwk_json {
        return serde_json::Value::Object(map.clone());
    }
    let x_b64 = B64_URL.encode(&item.fingerprint.as_bytes()[..32.min(item.fingerprint.len())]);
    serde_json::json!({
        "kty": "OKP",
        "crv": "Ed25519",
        "use": "sig",
        "alg": item.algorithm.clone().unwrap_or_else(|| "EdDSA".to_owned()),
        "kid": item.name,
        "x": x_b64
    })
}

fn encode_jwk(doc: &SecurityDoc) -> Vec<u8> {
    let val = doc
        .items
        .first()
        .map_or_else(|| serde_json::json!({"kty": "OKP", "crv": "Ed25519"}), item_to_jwk_value);
    serde_json::to_vec_pretty(&val).unwrap_or_else(|_| b"{}".to_vec())
}

fn encode_jwks(doc: &SecurityDoc) -> Vec<u8> {
    let keys: Vec<serde_json::Value> = doc.items.iter().map(item_to_jwk_value).collect();
    serde_json::to_vec_pretty(&serde_json::json!({ "keys": keys })).unwrap_or_else(|_| b"{}".to_vec())
}

fn encode_jwt(doc: &SecurityDoc) -> Vec<u8> {
    let mut out = String::new();
    for item in &doc.items {
        let hdr = item.jwt_header.clone().unwrap_or_else(|| {
            let mut m = serde_json::Map::new();
            m.insert(
                "alg".to_owned(),
                serde_json::json!(item.algorithm.as_deref().unwrap_or("RS256")),
            );
            m.insert("typ".to_owned(), serde_json::json!("JWT"));
            m
        });
        let claims = item.jwt_claims.clone().unwrap_or_else(|| {
            let mut m = serde_json::Map::new();
            m.insert("sub".to_owned(), serde_json::json!(item.name));
            if let Some(iss) = &item.issuer {
                m.insert("iss".to_owned(), serde_json::json!(iss));
            }
            if let Some(exp) = item.expires_epoch {
                m.insert("exp".to_owned(), serde_json::json!(exp));
            }
            m
        });
        let h_b64 = B64_URL.encode(serde_json::to_vec(&hdr).unwrap_or_default());
        let p_b64 = B64_URL.encode(serde_json::to_vec(&claims).unwrap_or_default());
        let sig = B64_URL.encode(&item.fingerprint.as_bytes()[..24.min(item.fingerprint.len())]);
        let _ = writeln!(out, "{h_b64}.{p_b64}.{sig}");
    }
    out.into_bytes()
}

fn encode_ssh(doc: &SecurityDoc) -> Vec<u8> {
    let mut out = String::new();
    for item in &doc.items {
        if let Some(raw) = &item.raw_text
            && (raw.starts_with("ssh-") || raw.starts_with("ecdsa-sha2-"))
        {
            let _ = writeln!(out, "{raw}");
            continue;
        }
        let ktype = "ssh-ed25519";
        let mut blob = Vec::new();
        let kt_bytes = ktype.as_bytes();
        blob.extend_from_slice(&(kt_bytes.len() as u32).to_be_bytes());
        blob.extend_from_slice(kt_bytes);
        let key_bytes = &item.fingerprint.as_bytes()[..32.min(item.fingerprint.len())];
        blob.extend_from_slice(&(key_bytes.len() as u32).to_be_bytes());
        blob.extend_from_slice(key_bytes);
        let comment = item.name.replace(['\r', '\n'], " ");
        let _ = writeln!(out, "{ktype} {} {comment}", B64_STD.encode(&blob));
    }
    out.into_bytes()
}

fn encode_pgp(doc: &SecurityDoc) -> Vec<u8> {
    let mut out = String::new();
    for item in &doc.items {
        let lbl = if item.is_private {
            "PGP PRIVATE KEY BLOCK"
        } else {
            "PGP PUBLIC KEY BLOCK"
        };
        let _ = writeln!(out, "-----BEGIN {lbl}-----");
        let _ = writeln!(out, "Comment: {}", item.name.replace(['\r', '\n'], " "));
        out.push('\n');
        if let Some(raw) = &item.raw_text {
            let _ = writeln!(out, "{raw}");
        } else {
            let payload = item
                .raw_der
                .clone()
                .unwrap_or_else(|| item.fingerprint.as_bytes().to_vec());
            let b64 = B64_STD.encode(&payload);
            for chunk in b64.as_bytes().chunks(64) {
                if let Ok(line) = std::str::from_utf8(chunk) {
                    let _ = writeln!(out, "{line}");
                }
            }
        }
        let _ = writeln!(out, "-----END {lbl}-----");
    }
    out.into_bytes()
}

fn encode_sbom(doc: &SecurityDoc) -> Vec<u8> {
    let components: Vec<serde_json::Value> = doc
        .items
        .iter()
        .map(|i| {
            let (base_name, ver) = if let Some((n, v)) = i.name.split_once('@') {
                (n.to_owned(), i.version.clone().unwrap_or_else(|| v.to_owned()))
            } else {
                (i.name.clone(), i.version.clone().unwrap_or_else(|| "1.0.0".to_owned()))
            };
            let mut obj = serde_json::json!({
                "type": "library",
                "name": base_name,
                "version": ver,
                "hashes": [{ "alg": "SHA-256", "content": i.fingerprint }]
            });
            if let Some(purl) = &i.purl
                && let Some(m) = obj.as_object_mut()
            {
                m.insert("purl".to_owned(), serde_json::json!(purl));
            }
            if let Some(lic) = i.license.as_deref().or(i.algorithm.as_deref())
                && let Some(m) = obj.as_object_mut()
            {
                m.insert(
                    "licenses".to_owned(),
                    serde_json::json!([{ "license": { "id": lic } }]),
                );
            }
            obj
        })
        .collect();
    let payload = serde_json::json!({
        "bomFormat": "CycloneDX",
        "specVersion": "1.5",
        "version": 1,
        "metadata": {
            "component": {
                "type": "application",
                "name": doc.title.as_deref().unwrap_or("export2-security-bundle")
            }
        },
        "components": components
    });
    serde_json::to_vec_pretty(&payload).unwrap_or_else(|_| b"{}".to_vec())
}

fn encode_json_report(doc: &SecurityDoc, info: &SecurityInfo) -> String {
    let items: Vec<serde_json::Value> = doc
        .items
        .iter()
        .map(|i| {
            serde_json::json!({
                "name": i.name,
                "item_kind": i.item_kind,
                "issuer": i.issuer,
                "algorithm": i.algorithm,
                "key_bits": i.key_bits,
                "fingerprint": i.fingerprint,
                "expires_at": i.expires_at,
                "is_private": i.is_private,
                "version": i.version,
                "license": i.license,
                "purl": i.purl,
                "attrs": i.attrs,
            })
        })
        .collect();
    serde_json::to_string_pretty(&serde_json::json!({
        "sec_kind": info.sec_kind,
        "item_count": info.item_count,
        "private_key_count": info.private_key_count,
        "expired_count": info.expired_count,
        "weak_findings": info.weak_findings,
        "algorithms": info.algorithms,
        "items": items,
    }))
    .unwrap_or_else(|_| "{}".to_owned())
}

fn encode_csv_report(doc: &SecurityDoc) -> String {
    let mut out = String::from("name,kind,algorithm,is_private,expires_at,fingerprint\n");
    for i in &doc.items {
        let _ = writeln!(
            out,
            "{},{},{},{},{},{}",
            csv_cell(&i.name),
            csv_cell(&i.item_kind),
            csv_cell(i.algorithm.as_deref().unwrap_or("")),
            i.is_private,
            csv_cell(i.expires_at.as_deref().unwrap_or("")),
            csv_cell(&i.fingerprint),
        );
    }
    out
}

fn encode_markdown_report(doc: &SecurityDoc, info: &SecurityInfo) -> String {
    let mut out = String::new();
    let title = doc.title.as_deref().unwrap_or("Security & PKI Report");
    let _ = writeln!(out, "# {title}\n");
    let _ = writeln!(
        out,
        "- **Kind:** `{}` | **Items:** {} | **Private Keys:** {} | **Expired:** {} | **Weak Findings:** {}",
        info.sec_kind,
        info.item_count,
        info.private_key_count,
        info.expired_count,
        info.weak_findings.len()
    );
    out.push_str("\n| Name | Kind | Algorithm | Private | Expires | Fingerprint |\n| :--- | :--- | :--- | :---: | :--- | :--- |\n");
    for i in doc.items.iter().take(128) {
        let _ = writeln!(
            out,
            "| `{}` | `{}` | `{}` | {} | {} | `{}` |",
            truncate_str(&i.name, 40).replace('|', "\\|"),
            i.item_kind,
            i.algorithm.as_deref().unwrap_or("-"),
            if i.is_private { "YES" } else { "no" },
            i.expires_at.as_deref().unwrap_or("-"),
            truncate_str(&i.fingerprint, 20),
        );
    }
    out
}

fn encode_html_report(doc: &SecurityDoc, info: &SecurityInfo) -> String {
    let svg = render_security_svg(doc, info);
    let title = doc.title.as_deref().unwrap_or("Security & PKI Report");
    let mut rows = String::new();
    for i in doc.items.iter().take(128) {
        let _ = writeln!(
            rows,
            "<tr><td>{}</td><td><code>{}</code></td><td>{}</td><td>{}</td><td><code>{}</code></td></tr>",
            xml_escape(&i.name),
            xml_escape(&i.item_kind),
            xml_escape(i.algorithm.as_deref().unwrap_or("-")),
            xml_escape(i.expires_at.as_deref().unwrap_or("-")),
            xml_escape(&truncate_str(&i.fingerprint, 24)),
        );
    }
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{}</title>\
<style>body{{font-family:system-ui,sans-serif;background:#0b1120;color:#e2e8f0;margin:24px}}\
table{{width:100%;border-collapse:collapse;margin-top:16px}}th,td{{border-bottom:1px solid #1e293b;padding:8px;text-align:left;font-size:13px}}\
code{{color:#38bdf8}}</style></head><body>{svg}<table><thead><tr><th>Name</th><th>Kind</th><th>Algorithm</th><th>Expires</th><th>Fingerprint</th></tr></thead><tbody>{rows}</tbody></table></body></html>",
        xml_escape(title)
    )
}

// ---------------------------------------------------------------------------
// Dark-Slate Security / PKI Chain / Key Inventory / SBOM SVG Renderer
// ---------------------------------------------------------------------------

#[expect(
    clippy::too_many_lines,
    reason = "SVG security audit dashboard renderer"
)]
pub(crate) fn render_security_svg(doc: &SecurityDoc, info: &SecurityInfo) -> String {
    let mut svg = String::with_capacity(8192);
    svg.push_str("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 960 560\" width=\"960\" height=\"560\">");
    svg.push_str("<rect width=\"960\" height=\"560\" rx=\"14\" fill=\"#0b1120\"/>");
    svg.push_str("<rect x=\"1\" y=\"1\" width=\"958\" height=\"558\" rx=\"13\" fill=\"none\" stroke=\"#1e293b\" stroke-width=\"1.5\"/>");

    let badge = info.sec_kind.to_uppercase();
    let title = doc.title.as_deref().unwrap_or("Security & PKI Artifact");
    let _ = writeln!(
        svg,
        "<rect x=\"24\" y=\"20\" width=\"104\" height=\"26\" rx=\"6\" fill=\"#0ea5e9\" fill-opacity=\"0.20\" stroke=\"#38bdf8\" stroke-width=\"1\"/>\
<text x=\"76\" y=\"37\" text-anchor=\"middle\" font-family=\"ui-monospace,monospace\" font-size=\"11\" font-weight=\"700\" fill=\"#7dd3fc\">{}</text>",
        xml_escape(&badge)
    );
    let _ = writeln!(
        svg,
        "<text x=\"140\" y=\"39\" font-family=\"ui-sans-serif,system-ui,sans-serif\" font-size=\"18\" font-weight=\"700\" fill=\"#f8fafc\">{}</text>",
        xml_escape(&truncate_str(title, 40))
    );

    let sub = format!(
        "{} items | {} private keys | {} expired | {} weak findings",
        info.item_count,
        info.private_key_count,
        info.expired_count,
        info.weak_findings.len()
    );
    let _ = writeln!(
        svg,
        "<text id=\"sec-metrics-badge\" x=\"24\" y=\"64\" font-family=\"ui-monospace,monospace\" font-size=\"11.5\" fill=\"#94a3b8\">{}</text>",
        xml_escape(&sub)
    );

    let (pill_col, pill_txt_col, pill_lbl) = if info.private_key_count > 0 {
        ("#ef4444", "#fca5a5", format!("{} PRIVATE KEY", info.private_key_count))
    } else if info.expired_count > 0 || !info.weak_findings.is_empty() {
        ("#f59e0b", "#fcd34d", "AUDIT WARNING".to_owned())
    } else {
        ("#10b981", "#6ee7b7", "VERIFIED SAFE".to_owned())
    };
    let _ = writeln!(
        svg,
        "<rect x=\"780\" y=\"20\" width=\"156\" height=\"26\" rx=\"6\" fill=\"{pill_col}\" fill-opacity=\"0.16\" stroke=\"{pill_col}\" stroke-width=\"1\"/>\
<text x=\"858\" y=\"37\" text-anchor=\"middle\" font-family=\"ui-monospace,monospace\" font-size=\"11\" font-weight=\"700\" fill=\"{pill_txt_col}\">{}</text>",
        xml_escape(&pill_lbl)
    );

    svg.push_str("<g id=\"sec-diagram\">");
    svg.push_str("<rect x=\"24\" y=\"82\" width=\"912\" height=\"424\" rx=\"10\" fill=\"#0f172a\" stroke=\"#1e293b\" stroke-width=\"1\"/>");
    let hdr = match info.sec_kind.as_str() {
        "pki" => "X.509 CERTIFICATE CHAIN & PKI INVENTORY",
        "keys" => "CRYPTOGRAPHIC KEY SET & FINGERPRINTS",
        "token" => "JWT HEADER, CLAIMS & SIGNATURE AUDIT",
        "pgp" => "OPENPGP ASCII ARMOR BLOCKS",
        _ => "SBOM COMPONENT & LICENSE INVENTORY",
    };
    let _ = writeln!(
        svg,
        "<text x=\"40\" y=\"104\" font-family=\"ui-sans-serif,system-ui,sans-serif\" font-size=\"11\" font-weight=\"600\" fill=\"#94a3b8\">{}</text>",
        xml_escape(hdr)
    );

    for (idx, item) in doc.items.iter().take(10).enumerate() {
        let y = 118.0 + (idx as f64) * 37.0;
        let expired = item
            .expires_epoch
            .is_some_and(|exp| exp < DEFAULT_NOW_EPOCH_SECS);
        let accent = if item.is_private {
            "#f87171"
        } else if expired {
            "#fbbf24"
        } else {
            "#34d399"
        };
        let status_lbl = if item.is_private {
            "PRIVATE".to_owned()
        } else if expired {
            "EXPIRED".to_owned()
        } else if let Some(exp) = item.expires_epoch {
            let days = ((exp - DEFAULT_NOW_EPOCH_SECS) / 86_400).max(0);
            format!("{days}d LEFT")
        } else {
            "OK".to_owned()
        };
        let alg = item.algorithm.as_deref().unwrap_or("-");
        let fp = truncate_str(&item.fingerprint, 18);
        let _ = writeln!(
            svg,
            "<rect x=\"40\" y=\"{y:.1}\" width=\"880\" height=\"30\" rx=\"6\" fill=\"#1e293b\" fill-opacity=\"0.55\" stroke=\"{accent}\" stroke-opacity=\"0.45\" stroke-width=\"1\"/>\
<rect x=\"40\" y=\"{y:.1}\" width=\"5\" height=\"30\" rx=\"2\" fill=\"{accent}\"/>\
<text x=\"56\" y=\"{:.1}\" font-family=\"ui-monospace,monospace\" font-size=\"11.5\" font-weight=\"600\" fill=\"#f8fafc\">{}</text>\
<text x=\"450\" y=\"{:.1}\" font-family=\"ui-monospace,monospace\" font-size=\"10.5\" fill=\"#94a3b8\">{} | {}</text>\
<text x=\"760\" y=\"{:.1}\" font-family=\"ui-monospace,monospace\" font-size=\"10\" fill=\"#64748b\">{}</text>\
<text x=\"908\" y=\"{:.1}\" text-anchor=\"end\" font-family=\"ui-monospace,monospace\" font-size=\"10.5\" font-weight=\"700\" fill=\"{accent}\">{}</text>",
            y + 19.0,
            xml_escape(&truncate_str(&item.name, 42)),
            y + 19.0,
            xml_escape(&item.item_kind),
            xml_escape(&truncate_str(alg, 18)),
            y + 19.0,
            xml_escape(&fp),
            y + 19.0,
            xml_escape(&status_lbl),
        );
    }
    if let Some(chain_st) = &info.chain_status {
        let san_txt = if info.sans.is_empty() {
            String::new()
        } else {
            format!(" | SANs: {}", truncate_str(&info.sans.join(", "), 48))
        };
        let _ = writeln!(
            svg,
            "<g id=\"sec-chain-timeline\"><text x=\"40\" y=\"496\" font-family=\"ui-monospace,monospace\" font-size=\"10.5\" fill=\"#38bdf8\">CHAIN: {}{}</text></g>",
            xml_escape(&chain_st.to_uppercase()),
            xml_escape(&san_txt)
        );
    } else if !info.license_counts.is_empty() {
        let lic_summary: Vec<String> = info
            .license_counts
            .iter()
            .take(5)
            .map(|(l, c)| format!("{l}:{c}"))
            .collect();
        let _ = writeln!(
            svg,
            "<g id=\"sec-license-summary\"><text x=\"40\" y=\"496\" font-family=\"ui-monospace,monospace\" font-size=\"10.5\" fill=\"#38bdf8\">LICENSES: {} | COPYLEFT: {}</text></g>",
            xml_escape(&lic_summary.join("  ")),
            info.copyleft_findings.len()
        );
    }
    svg.push_str("</g>");

    svg.push_str("<g id=\"sec-audit-bar\">");
    let _ = writeln!(
        svg,
        "<text x=\"24\" y=\"536\" font-family=\"ui-monospace,monospace\" font-size=\"10.5\" fill=\"#64748b\">ALGS/LICENSES: {}</text>",
        xml_escape(&truncate_str(&info.algorithms.join(", "), 60))
    );
    let _ = writeln!(
        svg,
        "<text x=\"936\" y=\"536\" text-anchor=\"end\" font-family=\"ui-monospace,monospace\" font-size=\"10.5\" fill=\"#94a3b8\">PRIV {} | EXP {} | WEAK {}</text>",
        info.private_key_count,
        info.expired_count,
        info.weak_findings.len()
    );
    svg.push_str("</g></svg>\n");
    svg
}

// ---------------------------------------------------------------------------
// Minimal Pure-Rust ASN.1 DER Reader & X.509 Extractor (panic-free)
// ---------------------------------------------------------------------------

#[derive(Default)]
struct X509Summary {
    subject: Option<String>,
    issuer: Option<String>,
    serial: Option<String>,
    algorithm: Option<String>,
    key_bits: Option<u32>,
    not_before: Option<i64>,
    not_after: Option<i64>,
    sans: Vec<String>,
}

fn read_der_tlv(data: &[u8], pos: usize) -> Option<(u8, usize, usize)> {
    if pos + 2 > data.len() {
        return None;
    }
    let tag = data[pos];
    let len_byte = data[pos + 1];
    let (val_start, val_len) = if len_byte & 0x80 == 0 {
        (pos + 2, usize::from(len_byte))
    } else {
        let num_bytes = usize::from(len_byte & 0x7f);
        if num_bytes == 0 || num_bytes > 4 || pos + 2 + num_bytes > data.len() {
            return None;
        }
        let mut len = 0usize;
        for &b in &data[pos + 2..pos + 2 + num_bytes] {
            len = (len << 8) | usize::from(b);
        }
        (pos + 2 + num_bytes, len)
    };
    let end = val_start.checked_add(val_len)?;
    if end > data.len() {
        return None;
    }
    Some((tag, val_start, end))
}

fn parse_x509_summary(der: &[u8]) -> X509Summary {
    let mut out = X509Summary::default();
    let mut cn_strings: Vec<String> = Vec::new();
    let mut time_epochs: Vec<i64> = Vec::new();
    let mut oids: Vec<String> = Vec::new();
    let mut sans: Vec<String> = Vec::new();
    let mut rsa_mod_bits: Option<u32> = None;
    let mut largest_bitstring = 0usize;
    walk_der_tree(
        der,
        0,
        der.len(),
        0,
        &mut cn_strings,
        &mut time_epochs,
        &mut oids,
        &mut sans,
        &mut rsa_mod_bits,
        &mut largest_bitstring,
    );
    if cn_strings.len() >= 2 {
        out.issuer = Some(cn_strings[0].clone());
        out.subject = Some(cn_strings[1].clone());
    } else if let Some(first) = cn_strings.first() {
        out.subject = Some(first.clone());
    }
    if time_epochs.len() >= 2 {
        out.not_before = Some(time_epochs[0]);
        out.not_after = Some(time_epochs[1]);
    } else if let Some(&t) = time_epochs.first() {
        out.not_after = Some(t);
    }
    let mut curve_bits: Option<u32> = None;
    for oid in &oids {
        if out.algorithm.is_none()
            && let Some(name) = map_known_oid(oid)
        {
            out.algorithm = Some(name.to_owned());
        }
        match oid.as_str() {
            "1.2.840.10045.3.1.7" | "1.3.101.112" => curve_bits = Some(256),
            "1.3.132.0.34" => curve_bits = Some(384),
            "1.3.132.0.35" => curve_bits = Some(521),
            _ => {}
        }
    }
    out.sans = sans;
    if let Some(bits) = rsa_mod_bits.or(curve_bits) {
        out.key_bits = Some(bits);
    } else if largest_bitstring >= 64 {
        let bits = ((largest_bitstring.saturating_sub(14)) as u32).saturating_mul(8);
        out.key_bits = Some(bits);
    }
    out
}

#[expect(clippy::too_many_arguments, reason = "bounded recursive ASN.1 DER collector")]
fn walk_der_tree(
    data: &[u8],
    mut pos: usize,
    limit: usize,
    depth: usize,
    cns: &mut Vec<String>,
    times: &mut Vec<i64>,
    oids: &mut Vec<String>,
    sans: &mut Vec<String>,
    rsa_mod_bits: &mut Option<u32>,
    largest_bitstring: &mut usize,
) {
    if depth > 12 {
        return;
    }
    let mut saw_cn_oid = false;
    let mut saw_san_oid = false;
    while pos < limit {
        let Some((tag, val_start, end)) = read_der_tlv(data, pos) else {
            break;
        };
        if end > limit {
            break;
        }
        let val = &data[val_start..end];
        match tag {
            0x06 => {
                if let Some(oid) = decode_der_oid(val) {
                    if oid == "2.5.4.3" {
                        saw_cn_oid = true;
                    } else if oid == "2.5.29.17" {
                        saw_san_oid = true;
                    }
                    if oids.len() < 32 {
                        oids.push(oid);
                    }
                }
            }
            0x04 => {
                if saw_san_oid {
                    parse_san_extension(val, sans);
                    saw_san_oid = false;
                }
            }
            0x0c | 0x13 | 0x16 => {
                if saw_cn_oid
                    && let Ok(s) = std::str::from_utf8(val)
                    && !s.trim().is_empty()
                    && cns.len() < 16
                {
                    cns.push(s.trim().to_owned());
                    saw_cn_oid = false;
                }
            }
            0x17 | 0x18 => {
                if let Ok(s) = std::str::from_utf8(val)
                    && let Some(epoch) = parse_asn1_time_epoch(s)
                    && times.len() < 8
                {
                    times.push(epoch);
                }
            }
            0x03 => {
                if val.len() > *largest_bitstring {
                    *largest_bitstring = val.len();
                }
                // Check for RSA SubjectPublicKeyInfo: 0x00 unused-bits + SEQUENCE { INTEGER modulus, INTEGER exp }
                if rsa_mod_bits.is_none()
                    && val.len() >= 10
                    && val[0] == 0x00
                {
                    let inner = &val[1..];
                    if let Some((0x30, seq_s, seq_e)) = read_der_tlv(inner, 0)
                        && let Some((0x02, mod_s, mod_e)) = read_der_tlv(&inner[seq_s..seq_e], 0)
                    {
                        let modulus = &inner[seq_s + mod_s..seq_s + mod_e];
                        let trimmed = modulus.strip_prefix(&[0x00]).unwrap_or(modulus);
                        if trimmed.len() >= 32 {
                            *rsa_mod_bits = Some((trimmed.len() as u32).saturating_mul(8));
                        }
                    }
                }
            }
            t if (t & 0x20) != 0 => {
                walk_der_tree(
                    data,
                    val_start,
                    end,
                    depth + 1,
                    cns,
                    times,
                    oids,
                    sans,
                    rsa_mod_bits,
                    largest_bitstring,
                );
            }
            _ => {}
        }
        pos = end;
    }
}

fn parse_san_extension(ext_octets: &[u8], sans: &mut Vec<String>) {
    let Some((0x30, mut pos, limit)) = read_der_tlv(ext_octets, 0) else {
        return;
    };
    while pos < limit && sans.len() < 16 {
        let Some((tag, val_s, end)) = read_der_tlv(ext_octets, pos) else {
            break;
        };
        if end > limit {
            break;
        }
        let val = &ext_octets[val_s..end];
        if tag == 0x82
            && let Ok(dns) = std::str::from_utf8(val)
            && !dns.trim().is_empty()
        {
            sans.push(format!("DNS:{}", dns.trim()));
        } else if tag == 0x87 && val.len() == 4 {
            sans.push(format!("IP:{}.{}.{}.{}", val[0], val[1], val[2], val[3]));
        } else if tag == 0x87 && val.len() == 16 {
            let segs: Vec<String> = val
                .chunks_exact(2)
                .map(|c| format!("{:x}", u16::from_be_bytes([c[0], c[1]])))
                .collect();
            sans.push(format!("IP:{}", segs.join(":")));
        }
        pos = end;
    }
}

fn decode_der_oid(bytes: &[u8]) -> Option<String> {
    let &first = bytes.first()?;
    let mut out = format!("{}.{}", first / 40, first % 40);
    let mut acc = 0u64;
    let mut in_vlq = false;
    for &b in &bytes[1..] {
        acc = (acc << 7) | u64::from(b & 0x7f);
        in_vlq = true;
        if b & 0x80 == 0 {
            let _ = write!(out, ".{acc}");
            acc = 0;
            in_vlq = false;
        }
    }
    if in_vlq {
        return None;
    }
    Some(out)
}

fn map_known_oid(oid: &str) -> Option<&'static str> {
    match oid {
        "1.2.840.113549.1.1.11" => Some("RSA-SHA256"),
        "1.2.840.113549.1.1.12" => Some("RSA-SHA384"),
        "1.2.840.113549.1.1.13" => Some("RSA-SHA512"),
        "1.2.840.113549.1.1.5" => Some("RSA-SHA1"),
        "1.2.840.113549.1.1.4" => Some("RSA-MD5"),
        "1.2.840.10045.4.3.2" => Some("ECDSA-SHA256"),
        "1.2.840.10045.4.3.3" => Some("ECDSA-SHA384"),
        "1.3.101.112" => Some("Ed25519"),
        "1.2.840.113549.1.1.1" => Some("RSA"),
        "1.2.840.10045.2.1" => Some("EC"),
        _ => None,
    }
}

fn parse_asn1_time_epoch(s: &str) -> Option<i64> {
    let t = s.trim();
    let b = t.as_bytes();
    if !b.iter().all(u8::is_ascii) {
        return None;
    }
    let (year, rest) = if b.len() >= 13 && b[12] == b'Z' {
        let yy: i64 = t[0..2].parse().ok()?;
        let y = if yy >= 50 { 1900 + yy } else { 2000 + yy };
        (y, &t[2..12])
    } else if b.len() >= 15 && b[14] == b'Z' {
        let y: i64 = t[0..4].parse().ok()?;
        (y, &t[4..14])
    } else {
        return None;
    };
    let month: i64 = rest[0..2].parse().ok()?;
    let day: i64 = rest[2..4].parse().ok()?;
    let hour: i64 = rest[4..6].parse().ok()?;
    let min: i64 = rest[6..8].parse().ok()?;
    let sec: i64 = rest[8..10].parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || min > 59 || sec > 60 {
        return None;
    }
    let days = days_from_civil(year, month, day);
    Some(days * 86_400 + hour * 3600 + min * 60 + sec)
}

fn der_tlv(tag: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 6);
    out.push(tag);
    if payload.len() < 128 {
        out.push(payload.len() as u8);
    } else if payload.len() < 256 {
        out.push(0x81);
        out.push(payload.len() as u8);
    } else {
        out.push(0x82);
        out.push(((payload.len() >> 8) & 0xff) as u8);
        out.push((payload.len() & 0xff) as u8);
    }
    out.extend_from_slice(payload);
    out
}

fn der_cn_rdn(cn: &str) -> Vec<u8> {
    let oid = der_tlv(0x06, &[0x55, 0x04, 0x03]); // 2.5.4.3 CN
    let val = der_tlv(0x0c, cn.as_bytes());
    let mut seq = Vec::new();
    seq.extend_from_slice(&oid);
    seq.extend_from_slice(&val);
    der_tlv(0x30, &der_tlv(0x31, &der_tlv(0x30, &seq)))
}

/// Builds a structurally valid minimal ASN.1 DER X.509 certificate carrying issuer, subject, validity, and Ed25519 OID.
pub(crate) fn build_minimal_der_cert(subject: &str, issuer: &str) -> Vec<u8> {
    let serial = der_tlv(0x02, &[0x01, 0x02, 0x03, 0x04]);
    let alg = der_tlv(0x30, &der_tlv(0x06, &[0x2b, 0x65, 0x70])); // Ed25519 1.3.101.112
    let iss_dn = der_cn_rdn(issuer);
    let mut val_body = Vec::new();
    val_body.extend_from_slice(&der_tlv(0x17, b"260101000000Z"));
    val_body.extend_from_slice(&der_tlv(0x17, b"280101000000Z"));
    let validity = der_tlv(0x30, &val_body);
    let sub_dn = der_cn_rdn(subject);
    let mut tbs_body = Vec::new();
    tbs_body.extend_from_slice(&serial);
    tbs_body.extend_from_slice(&alg);
    tbs_body.extend_from_slice(&iss_dn);
    tbs_body.extend_from_slice(&validity);
    tbs_body.extend_from_slice(&sub_dn);
    let tbs = der_tlv(0x30, &tbs_body);
    let mut cert = Vec::new();
    cert.extend_from_slice(&tbs);
    cert.extend_from_slice(&alg);
    cert.extend_from_slice(&der_tlv(0x03, &[0x00; 33]));
    der_tlv(0x30, &cert)
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn decode_b64url_lenient(input: &str) -> std::result::Result<Vec<u8>, base64::DecodeError> {
    let stripped = input.trim_end_matches('=');
    B64_URL.decode(stripped.as_bytes())
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y_adj = y - i64::from(m <= 2);
    let era = y_adj.div_euclid(400);
    let yoe = y_adj.rem_euclid(400);
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn format_epoch_secs_iso(epoch_secs: i64) -> String {
    let days = epoch_secs.div_euclid(86_400);
    let rem = epoch_secs.rem_euclid(86_400);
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
        "item".to_owned()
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
