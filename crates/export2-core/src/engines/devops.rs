//! Pure-Rust Cloud, `DevOps`, `IaC` & API Schema engine (`#![forbid(unsafe_code)]`).
//!
//! Supports 9 `DevOps`, container, `IaC`, and API schema formats (`MediaKind::Devops`) with zero new dependencies:
//! - **`Dockerfile`** (`.dockerfile`): Multi-stage container build instructions (`FROM`, `ENV`, `EXPOSE`, `USER`, `RUN`)
//! - **Docker Compose** (`.compose`): Multi-service container stacks (`services`, `image`, `ports`, `depends_on`, `environment`)
//! - **Kubernetes Manifest** (`.k8s`): Multi-document `YAML` (`Deployment`, `Service`, `Ingress`, `ConfigMap`, `Secret`)
//! - **Terraform HCL** (`.tf`): Infrastructure blocks (`resource`, `data`, `module`, `variable`, `output`, `provider`)
//! - **`OpenAPI`** (`.openapi`): `OpenAPI` 3.x / Swagger 2.0 JSON or `YAML` REST API specifications (`paths`, `components.schemas`)
//! - **`GraphQL` SDL** (`.graphql`, `.gql`): `GraphQL` schema definitions (`type`, `input`, `interface`, `enum`, `union`, `scalar`)
//! - **`Protobuf`** (`.proto`): Protocol Buffers v2/v3 IDL (`syntax`, `package`, `message`, `enum`, `service`, `rpc`)
//! - **`GitHub` Actions** (`.gha`): CI/CD workflow `YAML` (`on`, `permissions`, `jobs`, `runs-on`, `steps`, `uses`)
//! - **Helm Chart / Values** (`.helm`): Helm chart metadata & values `YAML` (`Chart.yaml`, `values.yaml`, `image`, `resources`)

use std::collections::BTreeSet;
use std::fmt::Write as _;

use serde_json::{Value as JsonValue, json};
use serde_yaml::Value as YamlValue;

use crate::bundle::BundleEntry;
use crate::diff::DevopsDiff;
use crate::error::{Error, Result};
use crate::format::{Format, MediaKind};
use crate::inspect::{AssetInspection, DevopsInfo, DevopsItemPreview};
use crate::recipe::Operation;

const MAX_DEVOPS_ITEMS: usize = 4_096;

#[derive(Debug, Clone, Default)]
#[expect(clippy::struct_excessive_bools, reason = "distinct orthogonal DevOps security risk flags")]
pub(crate) struct DevopsItem {
    pub(crate) name: String,
    pub(crate) item_kind: String,
    pub(crate) api_or_pkg: Option<String>,
    pub(crate) image_or_type: Option<String>,
    pub(crate) ports: Vec<String>,
    pub(crate) deps: Vec<String>,
    pub(crate) fields: Vec<(String, String)>,
    pub(crate) env: Vec<(String, String)>,
    pub(crate) user: Option<String>,
    pub(crate) privileged: bool,
    pub(crate) has_limits: bool,
    pub(crate) wide_cidr: bool,
    pub(crate) write_all_perms: bool,
    pub(crate) raw_lines: Vec<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct DevopsDoc {
    pub(crate) devops_kind: String,
    pub(crate) title: Option<String>,
    pub(crate) version: Option<String>,
    pub(crate) items: Vec<DevopsItem>,
}

// ---------------------------------------------------------------------------
// Public Crate Entrypoints
// ---------------------------------------------------------------------------

pub(crate) fn inspect(format: Format, bytes: &[u8]) -> Result<AssetInspection> {
    let doc = parse_devops(format, bytes)?;
    let info = build_devops_info(&doc);
    Ok(AssetInspection {
        format,
        kind: MediaKind::Devops,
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
        network: None,
        devops: Some(info),
        export_targets: format.export_targets().to_vec(),
    })
}

pub(crate) fn process(
    format: Format,
    bytes: &[u8],
    ops: &[Operation],
    target: Format,
) -> Result<(Vec<u8>, Vec<String>)> {
    let mut doc = parse_devops(format, bytes)?;
    let mut applied = Vec::new();

    for op in ops {
        match op {
            Operation::DevopsPinVersions { default_tag } => {
                let pinned = apply_pin_versions(&mut doc, default_tag);
                applied.push(format!("devops-pin-versions ({pinned} refs pinned)"));
            }
            Operation::DevopsRedactSecrets => {
                let redacted = apply_redact_secrets(&mut doc);
                applied.push(format!("devops-redact-secrets ({redacted} secrets masked)"));
            }
            Operation::DevopsHarden => {
                let hardened = apply_harden(&mut doc);
                applied.push(format!("devops-harden ({hardened} security hardening fixes)"));
            }
            Operation::DevopsFilter { kind, query } => {
                let before = doc.items.len();
                apply_filter(&mut doc, kind.as_deref(), query.as_deref());
                applied.push(format!(
                    "devops-filter ({before} -> {} items)",
                    doc.items.len()
                ));
            }
            Operation::DevopsDedupe => {
                let before = doc.items.len();
                apply_dedupe(&mut doc);
                applied.push(format!(
                    "devops-dedupe ({before} -> {} items)",
                    doc.items.len()
                ));
            }
            Operation::DevopsSort { by, descending } => {
                apply_sort(&mut doc, by, *descending);
                applied.push(format!(
                    "devops-sort ({by}, {})",
                    if *descending { "desc" } else { "asc" }
                ));
            }
            _ => {}
        }
    }

    let out = encode_devops(&doc, target)?;
    Ok((out, applied))
}

/// Merges multiple `DevOps`, `IaC`, container, or API schema files into one unified target artifact.
pub fn merge_devops(inputs: &[(&str, &[u8])], target: Format) -> Result<Vec<u8>> {
    if inputs.is_empty() {
        return Err(Error::codec(
            "devops",
            "merge_devops requires at least one input",
        ));
    }
    let mut merged = DevopsDoc {
        devops_kind: devops_kind_for_format(target).to_owned(),
        title: Some("Merged DevOps & Schema Bundle".to_owned()),
        version: Some("1.0.0".to_owned()),
        items: Vec::new(),
    };
    for (name, bytes) in inputs {
        let fmt = Format::detect(Some(std::path::Path::new(name)), bytes)?;
        let doc = parse_devops(fmt, bytes)?;
        for item in doc.items {
            if merged.items.len() >= MAX_DEVOPS_ITEMS {
                break;
            }
            merged.items.push(item);
        }
    }
    apply_dedupe(&mut merged);
    encode_devops(&merged, target)
}

/// Computes a structural, pinning, secret-leak, and security hardening diff between two `DevOps`/schema files.
pub(crate) fn diff_devops(
    before_fmt: Format,
    before_bytes: &[u8],
    after_fmt: Format,
    after_bytes: &[u8],
) -> Option<DevopsDiff> {
    let doc_a = parse_devops(before_fmt, before_bytes).ok()?;
    let doc_b = parse_devops(after_fmt, after_bytes).ok()?;
    let info_a = build_devops_info(&doc_a);
    let info_b = build_devops_info(&doc_b);

    let keys_a: BTreeSet<String> = doc_a
        .items
        .iter()
        .map(|i| format!("{}:{}", i.item_kind, i.name))
        .collect();
    let keys_b: BTreeSet<String> = doc_b
        .items
        .iter()
        .map(|i| format!("{}:{}", i.item_kind, i.name))
        .collect();

    Some(DevopsDiff {
        item_count_before: info_a.item_count,
        item_count_after: info_b.item_count,
        unpinned_delta: (info_b.unpinned_images.len() as i64)
            - (info_a.unpinned_images.len() as i64),
        secrets_delta: (info_b.secret_findings.len() as i64)
            - (info_a.secret_findings.len() as i64),
        security_delta: (info_b.security_findings.len() as i64)
            - (info_a.security_findings.len() as i64),
        added_items: keys_b.difference(&keys_a).take(16).cloned().collect(),
        removed_items: keys_a.difference(&keys_b).take(16).cloned().collect(),
    })
}

/// Explodes multi-resource `DevOps`, `K8s`, Compose, `IaC`, or schema files into individual artifacts + audit JSON.
pub(crate) fn explode_devops(
    format: Format,
    bytes: &[u8],
    stem: &str,
) -> Result<Vec<BundleEntry>> {
    let doc = parse_devops(format, bytes)?;
    let info = build_devops_info(&doc);
    let mut entries = Vec::new();
    let ext = format.extension();

    for (idx, item) in doc.items.iter().take(64).enumerate() {
        let single = DevopsDoc {
            devops_kind: doc.devops_kind.clone(),
            title: Some(item.name.clone()),
            version: doc.version.clone(),
            items: vec![item.clone()],
        };
        let encoded = encode_devops(&single, format)?;
        let slug = sanitize_slug(&item.name);
        entries.push(BundleEntry {
            path: format!("{stem}/items/{:02}_{slug}.{ext}", idx + 1),
            bytes: encoded,
            input_bytes: bytes.len(),
            format: format.to_string(),
        });
    }

    let audit_json = encode_json_report(&doc, &info);
    entries.push(BundleEntry {
        path: format!("{stem}/devops-audit.json"),
        bytes: audit_json.into_bytes(),
        input_bytes: bytes.len(),
        format: "jsondata".to_owned(),
    });
    Ok(entries)
}

fn devops_kind_for_format(format: Format) -> &'static str {
    match format {
        Format::K8s => "k8s",
        Format::Terraform => "iac",
        Format::OpenApi | Format::Graphql | Format::Protobuf => "api",
        Format::GhActions => "ci",
        Format::Helm => "helm",
        _ => "container",
    }
}

// ---------------------------------------------------------------------------
// Parsers Across All 9 Formats
// ---------------------------------------------------------------------------

fn parse_devops(format: Format, bytes: &[u8]) -> Result<DevopsDoc> {
    let text = String::from_utf8_lossy(bytes);
    let doc = match format {
        Format::Dockerfile => parse_dockerfile(&text)?,
        Format::Compose => parse_compose(&text)?,
        Format::K8s => parse_k8s(&text)?,
        Format::Terraform => parse_terraform(&text)?,
        Format::OpenApi => parse_openapi(&text)?,
        Format::Graphql => parse_graphql(&text)?,
        Format::Protobuf => parse_protobuf(&text)?,
        Format::GhActions => parse_gh_actions(&text)?,
        Format::Helm => parse_helm(&text)?,
        _ => {
            return Err(Error::codec(
                "devops",
                format!("unsupported devops format: {format}"),
            ));
        }
    };
    if doc.items.is_empty() {
        return Err(Error::codec(
            format.extension(),
            "no valid DevOps, IaC, or schema items parsed from input",
        ));
    }
    Ok(doc)
}

// 1. Dockerfile
fn parse_dockerfile(text: &str) -> Result<DevopsDoc> {
    let mut items: Vec<DevopsItem> = Vec::new();
    let mut current: Option<DevopsItem> = None;

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.splitn(2, char::is_whitespace);
        let instr = parts.next().unwrap_or("").to_ascii_uppercase();
        let rest = parts.next().unwrap_or("").trim();

        if instr == "FROM" {
            if let Some(prev) = current.take()
                && items.len() < MAX_DEVOPS_ITEMS
            {
                items.push(prev);
            }
            let toks: Vec<&str> = rest.split_whitespace().collect();
            let mut img = toks.first().copied().unwrap_or("scratch");
            let mut stage_name: Option<String> = None;
            for (idx, t) in toks.iter().enumerate() {
                if t.starts_with("--platform=")
                    && let Some(next_img) = toks.get(idx + 1)
                {
                    img = next_img;
                }
                if t.eq_ignore_ascii_case("AS")
                    && let Some(alias) = toks.get(idx + 1)
                {
                    stage_name = Some((*alias).to_owned());
                }
            }
            let name = stage_name.unwrap_or_else(|| format!("stage-{}", items.len() + 1));
            current = Some(DevopsItem {
                name,
                item_kind: "stage".to_owned(),
                image_or_type: Some(img.to_owned()),
                has_limits: true,
                raw_lines: vec![line.to_owned()],
                ..DevopsItem::default()
            });
            continue;
        }

        if let Some(stage) = current.as_mut() {
            stage.raw_lines.push(line.to_owned());
            match instr.as_str() {
                "EXPOSE" => {
                    for p in rest.split_whitespace() {
                        stage.ports.push(p.to_owned());
                    }
                }
                "USER" => {
                    stage.user = Some(rest.to_owned());
                }
                "ENV" | "ARG" => {
                    if let Some((k, v)) = rest.split_once('=') {
                        stage.env.push((
                            k.trim().to_owned(),
                            v.trim().trim_matches('"').to_owned(),
                        ));
                    } else if let Some((k, v)) = rest.split_once(char::is_whitespace) {
                        stage.env.push((k.trim().to_owned(), v.trim().to_owned()));
                    } else if !rest.is_empty() {
                        stage.env.push((rest.to_owned(), String::new()));
                    }
                }
                "COPY" => {
                    for tok in rest.split_whitespace() {
                        if let Some(from_stage) = tok.strip_prefix("--from=") {
                            stage.deps.push(from_stage.to_owned());
                        }
                    }
                }
                "WORKDIR" | "CMD" | "ENTRYPOINT" | "RUN" => {
                    stage.fields.push((instr, truncate_str(rest, 80)));
                }
                _ => {}
            }
        }
    }
    if let Some(last) = current
        && items.len() < MAX_DEVOPS_ITEMS
    {
        items.push(last);
    }
    if items.is_empty() {
        return Err(Error::codec(
            "dockerfile",
            "expected at least one `FROM <image>` instruction",
        ));
    }
    Ok(DevopsDoc {
        devops_kind: "container".to_owned(),
        title: Some("Dockerfile Build".to_owned()),
        version: None,
        items,
    })
}

// 2. Docker Compose YAML
fn parse_compose(text: &str) -> Result<DevopsDoc> {
    let root: YamlValue = serde_yaml::from_str(text)
        .map_err(|e| Error::codec("compose", format!("invalid Compose YAML: {e}")))?;
    let Some(services) = root.get("services").and_then(YamlValue::as_mapping) else {
        return Err(Error::codec(
            "compose",
            "expected top-level `services:` mapping in Docker Compose file",
        ));
    };
    let mut items = Vec::new();
    for (k, v) in services {
        if items.len() >= MAX_DEVOPS_ITEMS {
            break;
        }
        let Some(name) = k.as_str() else { continue };
        let image = v
            .get("image")
            .and_then(YamlValue::as_str)
            .map(str::to_owned);
        let mut ports = Vec::new();
        if let Some(seq) = v.get("ports").and_then(YamlValue::as_sequence) {
            for p in seq {
                if let Some(s) = p.as_str() {
                    ports.push(s.to_owned());
                } else if let Some(n) = p.as_u64() {
                    ports.push(n.to_string());
                }
            }
        }
        let mut deps = Vec::new();
        if let Some(d_seq) = v.get("depends_on").and_then(YamlValue::as_sequence) {
            for d in d_seq {
                if let Some(s) = d.as_str() {
                    deps.push(s.to_owned());
                }
            }
        } else if let Some(d_map) = v.get("depends_on").and_then(YamlValue::as_mapping) {
            for (dk, _) in d_map {
                if let Some(s) = dk.as_str() {
                    deps.push(s.to_owned());
                }
            }
        }
        let mut env = Vec::new();
        if let Some(e_map) = v.get("environment").and_then(YamlValue::as_mapping) {
            for (ek, ev) in e_map {
                if let Some(eks) = ek.as_str() {
                    env.push((eks.to_owned(), yaml_scalar_to_string(ev)));
                }
            }
        } else if let Some(e_seq) = v.get("environment").and_then(YamlValue::as_sequence) {
            for entry in e_seq {
                if let Some(s) = entry.as_str() {
                    if let Some((ek, ev)) = s.split_once('=') {
                        env.push((ek.trim().to_owned(), ev.trim().to_owned()));
                    } else {
                        env.push((s.to_owned(), String::new()));
                    }
                }
            }
        }
        let privileged = v
            .get("privileged")
            .and_then(YamlValue::as_bool)
            .unwrap_or(false);
        let user = v.get("user").and_then(YamlValue::as_str).map(str::to_owned);
        let has_limits = v
            .get("deploy")
            .and_then(|d| d.get("resources"))
            .and_then(|r| r.get("limits"))
            .is_some();
        items.push(DevopsItem {
            name: name.to_owned(),
            item_kind: "service".to_owned(),
            image_or_type: image,
            ports,
            deps,
            env,
            user,
            privileged,
            has_limits,
            ..DevopsItem::default()
        });
    }
    Ok(DevopsDoc {
        devops_kind: "container".to_owned(),
        title: root
            .get("name")
            .and_then(YamlValue::as_str)
            .map(str::to_owned)
            .or_else(|| Some("Docker Compose Stack".to_owned())),
        version: root
            .get("version")
            .and_then(YamlValue::as_str)
            .map(str::to_owned),
        items,
    })
}

// 3. Kubernetes multi-document YAML manifest
#[expect(
    clippy::too_many_lines,
    reason = "parses multi-doc Kubernetes manifests including containers, ports, securityContext, limits, and Secrets"
)]
fn parse_k8s(text: &str) -> Result<DevopsDoc> {
    let mut items = Vec::new();
    for raw_doc in text.split("\n---") {
        let trimmed = raw_doc.trim().trim_start_matches("---").trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(val) = serde_yaml::from_str::<YamlValue>(trimmed) else {
            continue;
        };
        let Some(kind) = val.get("kind").and_then(YamlValue::as_str) else {
            continue;
        };
        let api_version = val
            .get("apiVersion")
            .and_then(YamlValue::as_str)
            .unwrap_or("v1")
            .to_owned();
        let name = val
            .get("metadata")
            .and_then(|m| m.get("name"))
            .and_then(YamlValue::as_str)
            .unwrap_or("unnamed")
            .to_owned();
        let mut image: Option<String> = None;
        let mut ports = Vec::new();
        let mut env = Vec::new();
        let mut privileged = false;
        let mut has_limits = false;
        let mut user: Option<String> = None;
        let mut fields = Vec::new();

        // Workload containers (Deployment, StatefulSet, DaemonSet, Job, Pod)
        let containers = val
            .get("spec")
            .and_then(|s| s.get("template"))
            .and_then(|t| t.get("spec"))
            .and_then(|s| s.get("containers"))
            .or_else(|| val.get("spec").and_then(|s| s.get("containers")))
            .and_then(YamlValue::as_sequence);
        if let Some(c_list) = containers {
            for c in c_list {
                if image.is_none() {
                    image = c
                        .get("image")
                        .and_then(YamlValue::as_str)
                        .map(str::to_owned);
                }
                if let Some(p_seq) = c.get("ports").and_then(YamlValue::as_sequence) {
                    for p in p_seq {
                        if let Some(cp) = p.get("containerPort").and_then(YamlValue::as_u64) {
                            ports.push(cp.to_string());
                        }
                    }
                }
                if let Some(e_seq) = c.get("env").and_then(YamlValue::as_sequence) {
                    for e in e_seq {
                        if let Some(en) = e.get("name").and_then(YamlValue::as_str) {
                            let ev = e.get("value").map_or_else(String::new, yaml_scalar_to_string);
                            env.push((en.to_owned(), ev));
                        }
                    }
                }
                if let Some(sc) = c.get("securityContext") {
                    if sc.get("privileged").and_then(YamlValue::as_bool) == Some(true) {
                        privileged = true;
                    }
                    if sc.get("runAsNonRoot").and_then(YamlValue::as_bool) == Some(true) {
                        user = Some("non-root".to_owned());
                    }
                }
                if c.get("resources")
                    .and_then(|r| r.get("limits"))
                    .is_some()
                {
                    has_limits = true;
                }
            }
        } else {
            // Non-workload kinds (Service, ConfigMap, Secret, Ingress)
            has_limits = true;
            user = Some("n/a".to_owned());
        }

        if let Some(svc_ports) = val
            .get("spec")
            .and_then(|s| s.get("ports"))
            .and_then(YamlValue::as_sequence)
        {
            for p in svc_ports {
                if let Some(pn) = p.get("port").and_then(YamlValue::as_u64) {
                    ports.push(pn.to_string());
                }
            }
        }
        if let Some(replicas) = val
            .get("spec")
            .and_then(|s| s.get("replicas"))
            .and_then(YamlValue::as_u64)
        {
            fields.push(("replicas".to_owned(), replicas.to_string()));
        }
        for secret_key in ["stringData", "data"] {
            if let Some(map) = val.get(secret_key).and_then(YamlValue::as_mapping) {
                for (sk, sv) in map {
                    if let Some(sks) = sk.as_str() {
                        env.push((sks.to_owned(), yaml_scalar_to_string(sv)));
                    }
                }
            }
        }

        if items.len() < MAX_DEVOPS_ITEMS {
            items.push(DevopsItem {
                name,
                item_kind: kind.to_owned(),
                api_or_pkg: Some(api_version),
                image_or_type: image,
                ports,
                fields,
                env,
                user,
                privileged,
                has_limits,
                ..DevopsItem::default()
            });
        }
    }
    if items.is_empty() {
        return Err(Error::codec(
            "k8s",
            "expected Kubernetes YAML documents with `apiVersion` and `kind`",
        ));
    }
    Ok(DevopsDoc {
        devops_kind: "k8s".to_owned(),
        title: Some("Kubernetes Manifest".to_owned()),
        version: items.first().and_then(|i| i.api_or_pkg.clone()),
        items,
    })
}

// 4. Terraform HCL (.tf)
fn parse_terraform(text: &str) -> Result<DevopsDoc> {
    let mut items = Vec::new();
    let mut current: Option<DevopsItem> = None;
    let mut depth = 0i32;

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
            continue;
        }
        if depth == 0 && line.ends_with('{') {
            let head = line.trim_end_matches('{').trim();
            let toks = split_hcl_header(head);
            if let Some(block_type) = toks.first()
                && matches!(
                    block_type.as_str(),
                    "resource" | "data" | "module" | "variable" | "output" | "provider" | "locals" | "terraform"
                )
            {
                let (item_kind, res_type, name) = if toks.len() >= 3 {
                    (block_type.clone(), Some(toks[1].clone()), toks[2].clone())
                } else if toks.len() == 2 {
                    (block_type.clone(), None, toks[1].clone())
                } else {
                    (block_type.clone(), None, block_type.clone())
                };
                current = Some(DevopsItem {
                    name,
                    item_kind,
                    image_or_type: res_type,
                    has_limits: true,
                    user: Some("iac".to_owned()),
                    ..DevopsItem::default()
                });
                depth = 1;
                continue;
            }
        }
        if let Some(block) = current.as_mut() {
            let opens = line.bytes().filter(|&b| b == b'{').count() as i32;
            let closes = line.bytes().filter(|&b| b == b'}').count() as i32;
            depth += opens - closes;
            if depth <= 0 {
                depth = 0;
                if let Some(finished) = current.take()
                    && items.len() < MAX_DEVOPS_ITEMS
                {
                    items.push(finished);
                }
                continue;
            }
            if line.contains("0.0.0.0/0") {
                block.wide_cidr = true;
            }
            if let Some((k, v)) = line.split_once('=') {
                let key = k.trim().to_owned();
                let val = v.trim().trim_matches('"').to_owned();
                if is_secret_key_name(&key) || looks_like_secret_value(&val) {
                    block.env.push((key.clone(), val.clone()));
                }
                if key == "image" || key == "source" {
                    block.image_or_type = Some(val);
                } else {
                    block.fields.push((key, val));
                }
            }
        }
    }
    if let Some(last) = current
        && items.len() < MAX_DEVOPS_ITEMS
    {
        items.push(last);
    }
    if items.is_empty() {
        return Err(Error::codec(
            "tf",
            "expected Terraform HCL blocks (`resource`, `module`, `variable`, `provider`)",
        ));
    }
    Ok(DevopsDoc {
        devops_kind: "iac".to_owned(),
        title: Some("Terraform HCL Configuration".to_owned()),
        version: None,
        items,
    })
}

fn split_hcl_header(head: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    for ch in head.chars() {
        if ch == '"' {
            in_quotes = !in_quotes;
        } else if ch.is_whitespace() && !in_quotes {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
        } else {
            cur.push(ch);
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

// 5. OpenAPI 3.x / Swagger 2.0 (JSON or YAML)
#[expect(clippy::too_many_lines, reason = "parses both OpenAPI 3.x/Swagger 2.0 paths and component schemas")]
fn parse_openapi(text: &str) -> Result<DevopsDoc> {
    let json_val: JsonValue = serde_json::from_str(text)
        .or_else(|_| {
            serde_yaml::from_str::<YamlValue>(text)
                .ok()
                .and_then(|y| serde_json::to_value(y).ok())
                .ok_or_else(|| "invalid OpenAPI JSON/YAML".to_owned())
        })
        .map_err(|e| Error::codec("openapi", format!("invalid OpenAPI spec: {e}")))?;

    let version = json_val
        .get("openapi")
        .or_else(|| json_val.get("swagger"))
        .and_then(JsonValue::as_str)
        .map(str::to_owned);
    let title = json_val
        .get("info")
        .and_then(|i| i.get("title"))
        .and_then(JsonValue::as_str)
        .map_or_else(|| "OpenAPI Specification".to_owned(), str::to_owned);

    let mut items = Vec::new();
    if let Some(paths) = json_val.get("paths").and_then(JsonValue::as_object) {
        for (path, methods) in paths {
            if let Some(m_obj) = methods.as_object() {
                for (method, spec) in m_obj {
                    if items.len() >= MAX_DEVOPS_ITEMS {
                        break;
                    }
                    let op_id = spec
                        .get("operationId")
                        .and_then(JsonValue::as_str)
                        .unwrap_or("");
                    let summary = spec
                        .get("summary")
                        .and_then(JsonValue::as_str)
                        .unwrap_or("");
                    let mut fields = Vec::new();
                    if !op_id.is_empty() {
                        fields.push(("operationId".to_owned(), op_id.to_owned()));
                    }
                    if !summary.is_empty() {
                        fields.push(("summary".to_owned(), summary.to_owned()));
                    }
                    items.push(DevopsItem {
                        name: format!("{} {path}", method.to_ascii_uppercase()),
                        item_kind: "endpoint".to_owned(),
                        image_or_type: Some(method.to_ascii_uppercase()),
                        fields,
                        has_limits: true,
                        user: Some("api".to_owned()),
                        ..DevopsItem::default()
                    });
                }
            }
        }
    }
    let schemas = json_val
        .get("components")
        .and_then(|c| c.get("schemas"))
        .or_else(|| json_val.get("definitions"))
        .and_then(JsonValue::as_object);
    if let Some(s_obj) = schemas {
        for (name, schema) in s_obj {
            if items.len() >= MAX_DEVOPS_ITEMS {
                break;
            }
            let mut fields = Vec::new();
            if let Some(props) = schema.get("properties").and_then(JsonValue::as_object) {
                for (pk, pv) in props {
                    let pt = pv
                        .get("type")
                        .and_then(JsonValue::as_str)
                        .or_else(|| pv.get("$ref").and_then(JsonValue::as_str))
                        .unwrap_or("string");
                    fields.push((pk.clone(), pt.to_owned()));
                }
            }
            items.push(DevopsItem {
                name: name.clone(),
                item_kind: "schema".to_owned(),
                image_or_type: schema
                    .get("type")
                    .and_then(JsonValue::as_str)
                    .map(str::to_owned)
                    .or_else(|| Some("object".to_owned())),
                fields,
                has_limits: true,
                user: Some("api".to_owned()),
                ..DevopsItem::default()
            });
        }
    }
    if items.is_empty() {
        return Err(Error::codec(
            "openapi",
            "expected `paths` or `components.schemas` in OpenAPI document",
        ));
    }
    Ok(DevopsDoc {
        devops_kind: "api".to_owned(),
        title: Some(title),
        version,
        items,
    })
}

// 6. GraphQL SDL (.graphql / .gql)
fn parse_graphql(text: &str) -> Result<DevopsDoc> {
    let mut items = Vec::new();
    let mut current: Option<DevopsItem> = None;

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with("\"\"\"") {
            continue;
        }
        if current.is_none() {
            let toks: Vec<&str> = line.split_whitespace().collect();
            if toks.len() >= 2
                && matches!(
                    toks[0],
                    "type" | "input" | "interface" | "enum" | "union" | "scalar"
                )
            {
                let kind = toks[0].to_owned();
                let name = toks[1].trim_end_matches('{').to_owned();
                if kind == "scalar" || kind == "union" {
                    if items.len() < MAX_DEVOPS_ITEMS {
                        items.push(DevopsItem {
                            name,
                            item_kind: kind.clone(),
                            image_or_type: Some(kind),
                            has_limits: true,
                            user: Some("api".to_owned()),
                            ..DevopsItem::default()
                        });
                    }
                } else {
                    current = Some(DevopsItem {
                        name,
                        item_kind: kind.clone(),
                        image_or_type: Some(kind),
                        has_limits: true,
                        user: Some("api".to_owned()),
                        ..DevopsItem::default()
                    });
                }
            }
            continue;
        }
        if line.starts_with('}') {
            if let Some(done) = current.take()
                && items.len() < MAX_DEVOPS_ITEMS
            {
                items.push(done);
            }
            continue;
        }
        if let Some(obj) = current.as_mut() {
            if let Some((fname, ftype)) = line.split_once(':') {
                let field_name = fname.split('(').next().unwrap_or(fname).trim();
                let field_type = ftype.split('#').next().unwrap_or(ftype).trim();
                obj.fields
                    .push((field_name.to_owned(), field_type.to_owned()));
            } else if obj.item_kind == "enum" {
                obj.fields.push((line.to_owned(), "ENUM".to_owned()));
            }
        }
    }
    if let Some(last) = current
        && items.len() < MAX_DEVOPS_ITEMS
    {
        items.push(last);
    }
    if items.is_empty() {
        return Err(Error::codec(
            "graphql",
            "expected GraphQL SDL definitions (`type`, `input`, `enum`, `interface`)",
        ));
    }
    Ok(DevopsDoc {
        devops_kind: "api".to_owned(),
        title: Some("GraphQL Schema".to_owned()),
        version: None,
        items,
    })
}

// 7. Protocol Buffers (.proto)
fn parse_protobuf(text: &str) -> Result<DevopsDoc> {
    let mut items = Vec::new();
    let mut syntax: Option<String> = None;
    let mut package: Option<String> = None;
    let mut current: Option<DevopsItem> = None;

    for raw_line in text.lines() {
        let line = raw_line.split("//").next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("syntax")
            && let Some((_, v)) = rest.split_once('=')
        {
            syntax = Some(v.trim().trim_end_matches(';').trim_matches('"').to_owned());
            continue;
        }
        if let Some(rest) = line.strip_prefix("package ") {
            package = Some(rest.trim().trim_end_matches(';').to_owned());
            continue;
        }
        if current.is_none() {
            let toks: Vec<&str> = line.split_whitespace().collect();
            if toks.len() >= 2 && matches!(toks[0], "message" | "enum" | "service") {
                current = Some(DevopsItem {
                    name: toks[1].trim_end_matches('{').to_owned(),
                    item_kind: toks[0].to_owned(),
                    api_or_pkg: package.clone(),
                    image_or_type: Some(toks[0].to_owned()),
                    has_limits: true,
                    user: Some("api".to_owned()),
                    ..DevopsItem::default()
                });
            }
            continue;
        }
        if line.starts_with('}') {
            if let Some(done) = current.take()
                && items.len() < MAX_DEVOPS_ITEMS
            {
                items.push(done);
            }
            continue;
        }
        if let Some(obj) = current.as_mut() {
            if let Some(rpc_rest) = line.strip_prefix("rpc ") {
                let rpc_name = rpc_rest.split('(').next().unwrap_or("Rpc").trim();
                obj.fields
                    .push((rpc_name.to_owned(), truncate_str(rpc_rest, 60)));
            } else if let Some((lhs, _)) = line.split_once('=') {
                let toks: Vec<&str> = lhs.split_whitespace().collect();
                if toks.len() >= 2 {
                    let fname = toks[toks.len() - 1];
                    let ftype = toks[..toks.len() - 1].join(" ");
                    obj.fields.push((fname.to_owned(), ftype));
                } else if toks.len() == 1 {
                    obj.fields.push((toks[0].to_owned(), "ENUM".to_owned()));
                }
            }
        }
    }
    if let Some(last) = current
        && items.len() < MAX_DEVOPS_ITEMS
    {
        items.push(last);
    }
    if items.is_empty() {
        return Err(Error::codec(
            "proto",
            "expected Protobuf `message`, `enum`, or `service` definitions",
        ));
    }
    Ok(DevopsDoc {
        devops_kind: "api".to_owned(),
        title: package.or_else(|| Some("Protobuf Schema".to_owned())),
        version: syntax.or_else(|| Some("proto3".to_owned())),
        items,
    })
}

// 8. GitHub Actions Workflow YAML (.gha)
fn parse_gh_actions(text: &str) -> Result<DevopsDoc> {
    let root: YamlValue = serde_yaml::from_str(text)
        .map_err(|e| Error::codec("gha", format!("invalid GitHub Actions YAML: {e}")))?;
    let Some(jobs) = root.get("jobs").and_then(YamlValue::as_mapping) else {
        return Err(Error::codec(
            "gha",
            "expected top-level `jobs:` mapping in GitHub Actions workflow",
        ));
    };
    let workflow_write_all = root
        .get("permissions")
        .and_then(YamlValue::as_str)
        .is_some_and(|p| p.eq_ignore_ascii_case("write-all"));
    let mut top_env = Vec::new();
    if let Some(emap) = root.get("env").and_then(YamlValue::as_mapping) {
        for (ek, ev) in emap {
            if let Some(eks) = ek.as_str() {
                top_env.push((eks.to_owned(), yaml_scalar_to_string(ev)));
            }
        }
    }

    let mut items = Vec::new();
    for (jk, jv) in jobs {
        if items.len() >= MAX_DEVOPS_ITEMS {
            break;
        }
        let Some(job_name) = jk.as_str() else { continue };
        let runner = jv
            .get("runs-on")
            .and_then(YamlValue::as_str)
            .unwrap_or("ubuntu-latest")
            .to_owned();
        let mut deps = Vec::new();
        if let Some(needs_s) = jv.get("needs").and_then(YamlValue::as_str) {
            deps.push(needs_s.to_owned());
        } else if let Some(needs_seq) = jv.get("needs").and_then(YamlValue::as_sequence) {
            for n in needs_seq {
                if let Some(ns) = n.as_str() {
                    deps.push(ns.to_owned());
                }
            }
        }
        let mut fields = Vec::new();
        if let Some(steps) = jv.get("steps").and_then(YamlValue::as_sequence) {
            for (idx, step) in steps.iter().enumerate() {
                if let Some(uses) = step.get("uses").and_then(YamlValue::as_str) {
                    fields.push(("uses".to_owned(), uses.to_owned()));
                } else if let Some(run) = step.get("run").and_then(YamlValue::as_str) {
                    fields.push((format!("run_{}", idx + 1), truncate_str(run, 64)));
                }
            }
        }
        let mut env = top_env.clone();
        if let Some(jenv) = jv.get("env").and_then(YamlValue::as_mapping) {
            for (ek, ev) in jenv {
                if let Some(eks) = ek.as_str() {
                    env.push((eks.to_owned(), yaml_scalar_to_string(ev)));
                }
            }
        }
        let job_write_all = workflow_write_all
            || jv
                .get("permissions")
                .and_then(YamlValue::as_str)
                .is_some_and(|p| p.eq_ignore_ascii_case("write-all"));
        items.push(DevopsItem {
            name: job_name.to_owned(),
            item_kind: "job".to_owned(),
            image_or_type: Some(runner),
            deps,
            fields,
            env,
            has_limits: true,
            user: Some("ci".to_owned()),
            write_all_perms: job_write_all,
            ..DevopsItem::default()
        });
    }
    Ok(DevopsDoc {
        devops_kind: "ci".to_owned(),
        title: root
            .get("name")
            .and_then(YamlValue::as_str)
            .map(str::to_owned)
            .or_else(|| Some("GitHub Actions Workflow".to_owned())),
        version: None,
        items,
    })
}

// 9. Helm Chart / Values YAML (.helm)
fn parse_helm(text: &str) -> Result<DevopsDoc> {
    let root: YamlValue = serde_yaml::from_str(text)
        .map_err(|e| Error::codec("helm", format!("invalid Helm YAML: {e}")))?;
    let Some(map) = root.as_mapping() else {
        return Err(Error::codec("helm", "expected YAML mapping in Helm file"));
    };
    let name = root
        .get("name")
        .or_else(|| root.get("fullnameOverride"))
        .and_then(YamlValue::as_str)
        .unwrap_or("helm-chart")
        .to_owned();
    let version = root
        .get("version")
        .or_else(|| root.get("appVersion"))
        .and_then(YamlValue::as_str)
        .map(str::to_owned);
    let image = root.get("image").and_then(|img| {
        if let Some(s) = img.as_str() {
            return Some(s.to_owned());
        }
        let repo = img.get("repository").and_then(YamlValue::as_str)?;
        let tag = img
            .get("tag")
            .and_then(YamlValue::as_str)
            .unwrap_or("latest");
        Some(format!("{repo}:{tag}"))
    });
    let mut ports = Vec::new();
    if let Some(p) = root
        .get("service")
        .and_then(|s| s.get("port"))
        .and_then(YamlValue::as_u64)
    {
        ports.push(p.to_string());
    }
    let mut env = Vec::new();
    if let Some(emap) = root.get("env").and_then(YamlValue::as_mapping) {
        for (ek, ev) in emap {
            if let Some(eks) = ek.as_str() {
                env.push((eks.to_owned(), yaml_scalar_to_string(ev)));
            }
        }
    }
    let has_limits = root
        .get("resources")
        .and_then(|r| r.get("limits"))
        .is_some();
    let mut fields = Vec::new();
    for (k, v) in map {
        if let Some(ks) = k.as_str()
            && !matches!(ks, "env" | "image" | "resources")
        {
            fields.push((ks.to_owned(), truncate_str(&yaml_scalar_to_string(v), 64)));
        }
    }
    Ok(DevopsDoc {
        devops_kind: "helm".to_owned(),
        title: Some(name.clone()),
        version,
        items: vec![DevopsItem {
            name,
            item_kind: "chart".to_owned(),
            image_or_type: image,
            ports,
            fields,
            env,
            has_limits,
            user: Some("helm".to_owned()),
            ..DevopsItem::default()
        }],
    })
}

// ---------------------------------------------------------------------------
// 6 Symbolic DevOps & Schema Operations
// ---------------------------------------------------------------------------

fn is_unpinned_image(img: &str) -> bool {
    let trimmed = img.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("scratch")
        || trimmed.contains("@sha256:")
        || (trimmed.contains('_') && !trimmed.contains(':') && !trimmed.contains('/'))
        || matches!(
            trimmed,
            "object"
                | "array"
                | "string"
                | "integer"
                | "number"
                | "boolean"
                | "GET"
                | "POST"
                | "PUT"
                | "DELETE"
                | "PATCH"
                | "HEAD"
                | "OPTIONS"
                | "type"
                | "input"
                | "enum"
                | "interface"
                | "union"
                | "scalar"
                | "message"
                | "service"
        )
    {
        return false;
    }
    if trimmed.ends_with(":latest") || trimmed.ends_with("@main") || trimmed.ends_with("@master") {
        return true;
    }
    if trimmed.starts_with("ubuntu-") || trimmed.starts_with("macos-") || trimmed.starts_with("windows-") {
        return trimmed.ends_with("-latest");
    }
    // Container image without explicit tag
    !trimmed.contains(':') && !trimmed.contains('@') && !trimmed.contains('/')
}

fn pin_image_ref(img: &str, default_tag: &str) -> Option<String> {
    if !is_unpinned_image(img) {
        return None;
    }
    let tag = if default_tag.trim().is_empty() {
        "1.0.0"
    } else {
        default_tag.trim()
    };
    if let Some(base) = img.strip_suffix(":latest") {
        return Some(format!("{base}:{tag}"));
    }
    if let Some(base) = img.strip_suffix("@main").or_else(|| img.strip_suffix("@master")) {
        return Some(format!("{base}@v{tag}"));
    }
    if let Some(base) = img.strip_suffix("-latest") {
        return Some(format!("{base}-24.04"));
    }
    Some(format!("{img}:{tag}"))
}

fn apply_pin_versions(doc: &mut DevopsDoc, default_tag: &str) -> usize {
    let mut count = 0usize;
    for item in &mut doc.items {
        if let Some(img) = item.image_or_type.as_mut()
            && let Some(pinned) = pin_image_ref(img, default_tag)
        {
            *img = pinned;
            count += 1;
        }
        for (k, v) in &mut item.fields {
            if k == "uses"
                && (v.ends_with("@main") || v.ends_with("@master"))
                && let Some(pinned) = pin_image_ref(v, default_tag)
            {
                *v = pinned;
                count += 1;
            }
        }
    }
    count
}

fn is_secret_key_name(key: &str) -> bool {
    let up = key.to_ascii_uppercase();
    up.contains("SECRET")
        || up.contains("PASSWORD")
        || up.contains("PASSWD")
        || up.contains("API_KEY")
        || up.contains("TOKEN")
        || up.contains("PRIVATE_KEY")
}

fn looks_like_secret_value(val: &str) -> bool {
    let t = val.trim();
    if t.is_empty()
        || t == "${REDACTED}"
        || t == "[REDACTED]"
        || t.starts_with("${{ secrets.")
        || t.starts_with("var.")
    {
        return false;
    }
    t.starts_with("sk_live_")
        || t.starts_with("sk_test_")
        || t.starts_with("ghp_")
        || t.starts_with("AKIA")
        || t.contains("BEGIN PRIVATE KEY")
}

fn is_unredacted_secret_field(devops_kind: &str, key: &str, val: &str) -> bool {
    if val.is_empty() || val == "${REDACTED}" || val.starts_with("${{ secrets.") {
        return false;
    }
    if devops_kind == "api" {
        looks_like_secret_value(val)
    } else {
        is_secret_key_name(key) || looks_like_secret_value(val)
    }
}

fn apply_redact_secrets(doc: &mut DevopsDoc) -> usize {
    let mut count = 0usize;
    let dkind = doc.devops_kind.clone();
    for item in &mut doc.items {
        for (k, v) in &mut item.env {
            let unredacted = !v.is_empty()
                && v != "${REDACTED}"
                && !v.starts_with("${{ secrets.");
            if unredacted && (is_secret_key_name(k) || looks_like_secret_value(v)) {
                "${REDACTED}".clone_into(v);
                count += 1;
            }
        }
        for (k, v) in &mut item.fields {
            if is_unredacted_secret_field(&dkind, k, v) {
                "${REDACTED}".clone_into(v);
                count += 1;
            }
        }
    }
    count
}

fn apply_harden(doc: &mut DevopsDoc) -> usize {
    let mut count = 0usize;
    for item in &mut doc.items {
        if item.privileged {
            item.privileged = false;
            count += 1;
        }
        if item.wide_cidr {
            item.wide_cidr = false;
            for (_, v) in &mut item.fields {
                if v.contains("0.0.0.0/0") {
                    *v = v.replace("0.0.0.0/0", "10.0.0.0/8");
                }
            }
            count += 1;
        }
        if item.write_all_perms {
            item.write_all_perms = false;
            count += 1;
        }
        let needs_user = matches!(
            item.item_kind.as_str(),
            "stage" | "service" | "Deployment" | "StatefulSet" | "DaemonSet" | "Pod" | "Job"
        );
        if needs_user
            && (item.user.is_none()
                || item
                    .user
                    .as_deref()
                    .is_some_and(|u| u.eq_ignore_ascii_case("root") || u == "0"))
        {
            item.user = Some("10001:10001".to_owned());
            count += 1;
        }
        if !item.has_limits {
            item.has_limits = true;
            count += 1;
        }
    }
    count
}

fn apply_filter(doc: &mut DevopsDoc, kind: Option<&str>, query: Option<&str>) {
    let k_low = kind.map(str::to_ascii_lowercase);
    let q_low = query.map(str::to_ascii_lowercase);
    let filtered: Vec<DevopsItem> = doc
        .items
        .iter()
        .filter(|i| {
            if let Some(kl) = &k_low
                && !i.item_kind.to_ascii_lowercase().contains(kl)
            {
                return false;
            }
            if let Some(ql) = &q_low {
                let hit = i.name.to_ascii_lowercase().contains(ql)
                    || i.image_or_type
                        .as_deref()
                        .is_some_and(|s| s.to_ascii_lowercase().contains(ql))
                    || i.fields
                        .iter()
                        .any(|(fk, fv)| fk.to_ascii_lowercase().contains(ql) || fv.to_ascii_lowercase().contains(ql));
                if !hit {
                    return false;
                }
            }
            true
        })
        .cloned()
        .collect();
    if !filtered.is_empty() {
        doc.items = filtered;
    }
}

fn apply_dedupe(doc: &mut DevopsDoc) {
    let mut seen = BTreeSet::new();
    doc.items.retain(|i| {
        let key = format!("{}|{}", i.item_kind.to_ascii_lowercase(), i.name.to_ascii_lowercase());
        seen.insert(key)
    });
}

fn item_risk_score(item: &DevopsItem) -> u8 {
    let mut score = 0u8;
    if item.privileged {
        score += 3;
    }
    if item.wide_cidr || item.write_all_perms {
        score += 2;
    }
    if item
        .image_or_type
        .as_deref()
        .is_some_and(is_unpinned_image)
    {
        score += 1;
    }
    if !item.has_limits {
        score += 1;
    }
    score
}

fn apply_sort(doc: &mut DevopsDoc, by: &str, descending: bool) {
    match by.trim().to_ascii_lowercase().as_str() {
        "kind" | "type" => doc
            .items
            .sort_by_key(|a| a.item_kind.to_ascii_lowercase()),
        "risk" => doc.items.sort_by_key(item_risk_score),
        _ => doc.items.sort_by_key(|a| a.name.to_ascii_lowercase()),
    }
    if descending {
        doc.items.reverse();
    }
}

// ---------------------------------------------------------------------------
// Inspection & Audit Builder
// ---------------------------------------------------------------------------

pub(crate) fn build_devops_info(doc: &DevopsDoc) -> DevopsInfo {
    let mut unpinned_images = Vec::new();
    let mut secret_findings = Vec::new();
    let mut security_findings = Vec::new();
    let mut dependencies = BTreeSet::new();
    let mut preview_items = Vec::new();

    for item in &doc.items {
        let mut item_risk: Option<String> = None;
        if let Some(img) = &item.image_or_type
            && is_unpinned_image(img)
        {
            unpinned_images.push(format!("{}: {img}", item.name));
            item_risk = Some("unpinned".to_owned());
        }
        for (k, v) in &item.fields {
            if k == "uses" && (v.ends_with("@main") || v.ends_with("@master")) {
                unpinned_images.push(format!("{}: {v}", item.name));
                item_risk = Some("unpinned".to_owned());
            }
            if is_unredacted_secret_field(&doc.devops_kind, k, v) {
                secret_findings.push(format!("{}.{k}", item.name));
                item_risk = Some("secret".to_owned());
            }
        }
        for (k, v) in &item.env {
            if !v.is_empty()
                && v != "${REDACTED}"
                && !v.starts_with("${{ secrets.")
                && (is_secret_key_name(k) || looks_like_secret_value(v))
            {
                secret_findings.push(format!("{}.{k}", item.name));
                item_risk = Some("secret".to_owned());
            }
        }
        if item.privileged {
            security_findings.push(format!("{}: privileged container", item.name));
            item_risk = Some("privileged".to_owned());
        }
        if item.wide_cidr {
            security_findings.push(format!("{}: open 0.0.0.0/0 CIDR", item.name));
            item_risk = Some("open-cidr".to_owned());
        }
        if item.write_all_perms {
            security_findings.push(format!("{}: permissions: write-all", item.name));
            item_risk = Some("write-all".to_owned());
        }
        let needs_user = matches!(
            item.item_kind.as_str(),
            "stage" | "service" | "Deployment" | "StatefulSet" | "DaemonSet" | "Pod" | "Job"
        );
        if needs_user
            && (item.user.is_none()
                || item
                    .user
                    .as_deref()
                    .is_some_and(|u| u.eq_ignore_ascii_case("root") || u == "0"))
        {
            security_findings.push(format!("{}: runs as root", item.name));
            if item_risk.is_none() {
                item_risk = Some("root".to_owned());
            }
        }
        if !item.has_limits {
            security_findings.push(format!("{}: missing resource limits", item.name));
            if item_risk.is_none() {
                item_risk = Some("no-limits".to_owned());
            }
        }
        for dep in &item.deps {
            dependencies.insert(format!("{} -> {dep}", item.name));
        }
        if preview_items.len() < 24 {
            let detail = if !item.ports.is_empty() {
                Some(format!("ports: {}", item.ports.join(",")))
            } else if !item.fields.is_empty() {
                Some(format!("{} fields", item.fields.len()))
            } else {
                None
            };
            preview_items.push(DevopsItemPreview {
                name: truncate_str(&item.name, 48),
                item_kind: item.item_kind.clone(),
                image_or_type: item.image_or_type.clone(),
                detail,
                risk: item_risk,
            });
        }
    }

    DevopsInfo {
        devops_kind: doc.devops_kind.clone(),
        item_count: doc.items.len(),
        unpinned_images,
        secret_findings,
        security_findings,
        dependencies: dependencies.into_iter().take(16).collect(),
        preview_items,
    }
}

// ---------------------------------------------------------------------------
// Encoders Across All 9 Formats + JSON, CSV, Markdown, HTML, SVG, PNG
// ---------------------------------------------------------------------------

fn encode_devops(doc: &DevopsDoc, target: Format) -> Result<Vec<u8>> {
    let info = build_devops_info(doc);
    match target {
        Format::Dockerfile => Ok(encode_dockerfile(doc)),
        Format::Compose => Ok(encode_compose(doc)),
        Format::K8s => Ok(encode_k8s(doc)),
        Format::Terraform => Ok(encode_terraform(doc)),
        Format::OpenApi => Ok(encode_openapi(doc)),
        Format::Graphql => Ok(encode_graphql(doc)),
        Format::Protobuf => Ok(encode_protobuf(doc)),
        Format::GhActions => Ok(encode_gh_actions(doc)),
        Format::Helm => Ok(encode_helm(doc)),
        Format::JsonData => Ok(encode_json_report(doc, &info).into_bytes()),
        Format::Csv => Ok(encode_csv_report(doc).into_bytes()),
        Format::Markdown => Ok(encode_markdown_report(doc, &info).into_bytes()),
        Format::Html => Ok(encode_html_report(doc, &info).into_bytes()),
        Format::Svg => Ok(render_devops_svg(doc, &info).into_bytes()),
        Format::Png => {
            let svg = render_devops_svg(doc, &info);
            let res = crate::engines::svg::process(svg.as_bytes(), Format::Png, &[], None)?;
            Ok(res.0)
        }
        _ => Err(Error::UnsupportedConversion {
            from: Format::Dockerfile.to_string(),
            to: target.to_string(),
        }),
    }
}

fn encode_dockerfile(doc: &DevopsDoc) -> Vec<u8> {
    let mut out = String::new();
    for item in &doc.items {
        let img = item
            .image_or_type
            .as_deref()
            .unwrap_or("alpine:3.21");
        let alias = sanitize_slug(&item.name);
        let _ = writeln!(out, "FROM {img} AS {alias}");
        for (k, v) in &item.env {
            let _ = writeln!(out, "ENV {k}=\"{v}\"");
        }
        for p in &item.ports {
            let _ = writeln!(out, "EXPOSE {p}");
        }
        if let Some(u) = &item.user
            && !matches!(u.as_str(), "api" | "iac" | "ci" | "helm" | "n/a")
        {
            let _ = writeln!(out, "USER {u}");
        }
        out.push('\n');
    }
    out.into_bytes()
}

fn encode_compose(doc: &DevopsDoc) -> Vec<u8> {
    let mut out = String::from("services:\n");
    let mut seen_services = BTreeSet::new();
    for item in &doc.items {
        let svc = unique_key(&sanitize_slug(&item.name), &mut seen_services);
        let img = item.image_or_type.as_deref().unwrap_or("alpine:3.21");
        let _ = writeln!(out, "  {svc}:");
        let _ = writeln!(out, "    image: {}", json!(img));
        if let Some(u) = &item.user
            && !matches!(u.as_str(), "api" | "iac" | "ci" | "helm" | "n/a")
        {
            let _ = writeln!(out, "    user: {}", json!(u));
        }
        if item.privileged {
            out.push_str("    privileged: true\n");
        }
        if !item.ports.is_empty() {
            out.push_str("    ports:\n");
            for p in &item.ports {
                let _ = writeln!(out, "      - {}", json!(p));
            }
        }
        if !item.env.is_empty() {
            out.push_str("    environment:\n");
            let mut seen_env = BTreeSet::new();
            for (k, v) in &item.env {
                let ek = unique_key(&sanitize_env_key(k), &mut seen_env);
                let _ = writeln!(out, "      {ek}: {}", json!(v));
            }
        }
        if !item.deps.is_empty() {
            out.push_str("    depends_on:\n");
            for d in &item.deps {
                let _ = writeln!(out, "      - {}", sanitize_slug(d));
            }
        }
        if item.has_limits {
            out.push_str("    deploy:\n      resources:\n        limits:\n          cpus: \"0.50\"\n          memory: 256M\n");
        }
    }
    out.into_bytes()
}

fn encode_k8s(doc: &DevopsDoc) -> Vec<u8> {
    let mut out = String::new();
    for (idx, item) in doc.items.iter().enumerate() {
        if idx > 0 {
            out.push_str("---\n");
        }
        let kind = if matches!(
            item.item_kind.as_str(),
            "Deployment" | "Service" | "Ingress" | "ConfigMap" | "Secret" | "StatefulSet" | "Job" | "Pod"
        ) {
            item.item_kind.as_str()
        } else {
            "Deployment"
        };
        let api_v = item
            .api_or_pkg
            .as_deref()
            .unwrap_or(if kind == "Deployment" || kind == "StatefulSet" {
                "apps/v1"
            } else {
                "v1"
            });
        let name = sanitize_slug(&item.name);
        let _ = writeln!(out, "apiVersion: {api_v}");
        let _ = writeln!(out, "kind: {kind}");
        let _ = writeln!(out, "metadata:\n  name: {name}");
        if kind == "Secret" || kind == "ConfigMap" {
            out.push_str("stringData:\n");
            let mut seen_data = BTreeSet::new();
            for (k, v) in &item.env {
                let dk = unique_key(&sanitize_env_key(k), &mut seen_data);
                let _ = writeln!(out, "  {dk}: {}", json!(v));
            }
            continue;
        }
        if kind == "Service" {
            out.push_str("spec:\n  ports:\n");
            if item.ports.is_empty() {
                out.push_str("    - port: 8080\n");
            } else {
                for p in &item.ports {
                    let pnum = p.split(':').next().and_then(|s| s.parse::<u16>().ok()).unwrap_or(8080);
                    let _ = writeln!(out, "    - port: {pnum}");
                }
            }
            continue;
        }
        let img = item.image_or_type.as_deref().unwrap_or("alpine:3.21");
        let _ = writeln!(
            out,
            "spec:\n  replicas: 2\n  template:\n    spec:\n      containers:\n        - name: {name}\n          image: {}",
            json!(img)
        );
        if !item.ports.is_empty() {
            out.push_str("          ports:\n");
            for p in &item.ports {
                let pnum = p.split(':').next_back().and_then(|s| s.parse::<u16>().ok()).unwrap_or(8080);
                let _ = writeln!(out, "            - containerPort: {pnum}");
            }
        }
        if !item.env.is_empty() {
            out.push_str("          env:\n");
            for (k, v) in &item.env {
                let _ = writeln!(out, "            - name: {k}\n              value: {}", json!(v));
            }
        }
        let non_root = item
            .user
            .as_deref()
            .is_some_and(|u| !u.eq_ignore_ascii_case("root") && u != "0");
        if non_root || item.privileged {
            out.push_str("          securityContext:\n");
            if item.privileged {
                out.push_str("            privileged: true\n");
            }
            if non_root {
                out.push_str("            runAsNonRoot: true\n");
            }
        }
        if item.has_limits {
            out.push_str("          resources:\n            limits:\n              cpu: \"500m\"\n              memory: \"256Mi\"\n");
        }
    }
    out.into_bytes()
}

fn encode_terraform(doc: &DevopsDoc) -> Vec<u8> {
    let mut out = String::new();
    for item in &doc.items {
        let block_kind = match item.item_kind.as_str() {
            "resource" | "data" | "module" | "variable" | "output" | "provider" => {
                item.item_kind.as_str()
            }
            _ => "resource",
        };
        let name = sanitize_slug(&item.name);
        if block_kind == "resource" || block_kind == "data" {
            let rtype = item
                .image_or_type
                .as_deref()
                .filter(|s| s.contains('_'))
                .unwrap_or("kubernetes_deployment");
            let _ = writeln!(out, "{block_kind} \"{rtype}\" \"{name}\" {{");
        } else {
            let _ = writeln!(out, "{block_kind} \"{name}\" {{");
        }
        if let Some(img) = &item.image_or_type
            && !img.contains('_')
        {
            let _ = writeln!(out, "  image = {}", json!(img));
        }
        for (k, v) in &item.fields {
            let _ = writeln!(out, "  {} = {}", sanitize_slug(k), json!(v));
        }
        for (k, v) in &item.env {
            let _ = writeln!(out, "  {} = {}", sanitize_slug(k), json!(v));
        }
        out.push_str("}\n\n");
    }
    out.into_bytes()
}

fn encode_openapi(doc: &DevopsDoc) -> Vec<u8> {
    let mut paths = serde_json::Map::new();
    let mut schemas = serde_json::Map::new();
    for item in &doc.items {
        if item.item_kind == "endpoint"
            && let Some((method, path)) = item.name.split_once(' ')
        {
            let entry = paths
                .entry(path.to_owned())
                .or_insert_with(|| json!({}));
            if let Some(m_obj) = entry.as_object_mut() {
                m_obj.insert(
                    method.to_ascii_lowercase(),
                    json!({
                        "summary": item.fields.iter().find(|(k, _)| k == "summary").map_or("", |(_, v)| v.as_str()),
                        "responses": { "200": { "description": "OK" } }
                    }),
                );
            }
        } else {
            let mut props = serde_json::Map::new();
            for (k, v) in &item.fields {
                props.insert(k.clone(), json!({ "type": normalize_openapi_type(v) }));
            }
            if props.is_empty() {
                props.insert("id".to_owned(), json!({ "type": "string" }));
            }
            schemas.insert(
                item.name.clone(),
                json!({ "type": "object", "properties": props }),
            );
        }
    }
    if paths.is_empty() && schemas.is_empty() {
        paths.insert(
            "/health".to_owned(),
            json!({ "get": { "summary": "Health check", "responses": { "200": { "description": "OK" } } } }),
        );
    }
    let root = json!({
        "openapi": doc.version.as_deref().unwrap_or("3.1.0"),
        "info": {
            "title": doc.title.as_deref().unwrap_or("Export2 API"),
            "version": "1.0.0"
        },
        "paths": paths,
        "components": { "schemas": schemas }
    });
    serde_json::to_vec_pretty(&root).unwrap_or_default()
}

fn normalize_openapi_type(t: &str) -> &'static str {
    let low = t.to_ascii_lowercase();
    if low.contains("int") {
        "integer"
    } else if low.contains("float") || low.contains("double") || low.contains("num") {
        "number"
    } else if low.contains("bool") {
        "boolean"
    } else if low.contains("array") || low.starts_with('[') || low.starts_with("repeated ") {
        "array"
    } else {
        "string"
    }
}

fn encode_graphql(doc: &DevopsDoc) -> Vec<u8> {
    let mut out = String::new();
    for item in &doc.items {
        let kind = match item.item_kind.as_str() {
            "type" | "input" | "interface" | "enum" => item.item_kind.as_str(),
            _ => "type",
        };
        let tname = to_pascal_ident(&item.name);
        let _ = writeln!(out, "{kind} {tname} {{");
        if item.fields.is_empty() {
            out.push_str("  id: ID!\n");
        } else if kind == "enum" {
            for (f, _) in &item.fields {
                let _ = writeln!(out, "  {}", sanitize_slug(f).to_ascii_uppercase());
            }
        } else {
            for (fk, fv) in &item.fields {
                let gtype = match fv.to_ascii_lowercase().as_str() {
                    "integer" | "int" | "int32" | "int64" => "Int",
                    "number" | "float" | "double" => "Float",
                    "boolean" | "bool" => "Boolean",
                    s if s.ends_with('!') || s.starts_with('[') => fv.as_str(),
                    _ => "String",
                };
                let _ = writeln!(out, "  {}: {gtype}", sanitize_slug(fk));
            }
        }
        out.push_str("}\n\n");
    }
    out.into_bytes()
}

fn encode_protobuf(doc: &DevopsDoc) -> Vec<u8> {
    let mut out = String::from("syntax = \"proto3\";\npackage export2.v1;\n\n");
    for item in &doc.items {
        let mname = to_pascal_ident(&item.name);
        if item.item_kind == "enum" {
            let _ = writeln!(out, "enum {mname} {{");
            for (idx, (f, _)) in item.fields.iter().enumerate() {
                let _ = writeln!(out, "  {} = {idx};", sanitize_slug(f).to_ascii_uppercase());
            }
            if item.fields.is_empty() {
                let _ = writeln!(out, "  {}_UNSPECIFIED = 0;", sanitize_slug(&mname).to_ascii_uppercase());
            }
            out.push_str("}\n\n");
            continue;
        }
        let _ = writeln!(out, "message {mname} {{");
        if item.fields.is_empty() {
            out.push_str("  string id = 1;\n");
        } else {
            for (idx, (fk, fv)) in item.fields.iter().enumerate() {
                let ptype = match fv.to_ascii_lowercase().as_str() {
                    "integer" | "int" | "int32" => "int32",
                    "int64" => "int64",
                    "number" | "float" | "double" => "double",
                    "boolean" | "bool" => "bool",
                    _ => "string",
                };
                let _ = writeln!(out, "  {ptype} {} = {};", sanitize_slug(fk), idx + 1);
            }
        }
        out.push_str("}\n\n");
    }
    out.into_bytes()
}

fn encode_gh_actions(doc: &DevopsDoc) -> Vec<u8> {
    let title = doc.title.as_deref().unwrap_or("CI Workflow");
    let mut out = format!("name: {}\non:\n  push:\n    branches: [main]\n", json!(title));
    let any_write_all = doc.items.iter().any(|i| i.write_all_perms);
    if any_write_all {
        out.push_str("permissions: write-all\n");
    } else {
        out.push_str("permissions:\n  contents: read\n");
    }
    out.push_str("jobs:\n");
    let mut seen_jobs = BTreeSet::new();
    for item in &doc.items {
        let jid = unique_key(&sanitize_slug(&item.name), &mut seen_jobs);
        let runner = item
            .image_or_type
            .as_deref()
            .filter(|s| s.starts_with("ubuntu-") || s.starts_with("macos-") || s.starts_with("windows-"))
            .unwrap_or("ubuntu-24.04");
        let _ = writeln!(out, "  {jid}:");
        let _ = writeln!(out, "    runs-on: {runner}");
        if !item.deps.is_empty() {
            let needs: Vec<String> = item.deps.iter().map(|d| sanitize_slug(d)).collect();
            let _ = writeln!(out, "    needs: [{}]", needs.join(", "));
        }
        if !item.env.is_empty() {
            out.push_str("    env:\n");
            let mut seen_env = BTreeSet::new();
            for (k, v) in &item.env {
                let ek = unique_key(&sanitize_env_key(k), &mut seen_env);
                let _ = writeln!(out, "      {ek}: {}", json!(v));
            }
        }
        out.push_str("    steps:\n");
        let mut wrote_step = false;
        for (k, v) in &item.fields {
            if k == "uses" {
                let _ = writeln!(out, "      - uses: {}", json!(v));
                wrote_step = true;
            } else if k.starts_with("run") {
                let _ = writeln!(out, "      - run: {}", json!(v));
                wrote_step = true;
            }
        }
        if !wrote_step {
            out.push_str("      - uses: actions/checkout@v4\n");
        }
    }
    out.into_bytes()
}

fn encode_helm(doc: &DevopsDoc) -> Vec<u8> {
    let first = doc.items.first();
    let name = doc
        .title
        .as_deref()
        .or_else(|| first.map(|i| i.name.as_str()))
        .unwrap_or("export2-app");
    let img = first
        .and_then(|i| i.image_or_type.as_deref())
        .unwrap_or("nginx:1.27-alpine");
    let (repo, tag) = img.rsplit_once(':').unwrap_or((img, "1.0.0"));
    let mut out = format!(
        "apiVersion: v2\nname: {}\nversion: {}\nreplicaCount: 2\nimage:\n  repository: {}\n  tag: {}\n",
        sanitize_slug(name),
        json!(doc.version.as_deref().unwrap_or("0.1.0")),
        json!(repo),
        json!(tag)
    );
    if let Some(item) = first {
        if let Some(p) = item.ports.first() {
            let pnum = p.split(':').next().and_then(|s| s.parse::<u16>().ok()).unwrap_or(8080);
            let _ = writeln!(out, "service:\n  type: ClusterIP\n  port: {pnum}");
        }
        if !item.env.is_empty() {
            out.push_str("env:\n");
            let mut seen_env = BTreeSet::new();
            for (k, v) in &item.env {
                let ek = unique_key(&sanitize_env_key(k), &mut seen_env);
                let _ = writeln!(out, "  {ek}: {}", json!(v));
            }
        }
        if item.has_limits {
            out.push_str("resources:\n  limits:\n    cpu: 500m\n    memory: 256Mi\n");
        }
    }
    out.into_bytes()
}

fn encode_json_report(doc: &DevopsDoc, info: &DevopsInfo) -> String {
    let items: Vec<JsonValue> = doc
        .items
        .iter()
        .map(|i| {
            json!({
                "name": i.name,
                "kind": i.item_kind,
                "image_or_type": i.image_or_type,
                "ports": i.ports,
                "deps": i.deps,
                "user": i.user,
                "privileged": i.privileged,
                "has_limits": i.has_limits,
                "env_count": i.env.len(),
                "field_count": i.fields.len(),
            })
        })
        .collect();
    serde_json::to_string_pretty(&json!({
        "title": doc.title,
        "version": doc.version,
        "summary": info,
        "items": items,
    }))
    .unwrap_or_else(|_| "{}".to_owned())
}

fn encode_csv_report(doc: &DevopsDoc) -> String {
    let mut out = String::from("name,kind,image_or_type,ports,user,privileged,has_limits\n");
    for i in &doc.items {
        let _ = writeln!(
            out,
            "{},{},{},{},{},{},{}",
            csv_cell(&i.name),
            csv_cell(&i.item_kind),
            csv_cell(i.image_or_type.as_deref().unwrap_or("")),
            csv_cell(&i.ports.join(";")),
            csv_cell(i.user.as_deref().unwrap_or("")),
            i.privileged,
            i.has_limits
        );
    }
    out
}

fn encode_markdown_report(doc: &DevopsDoc, info: &DevopsInfo) -> String {
    let title = doc.title.as_deref().unwrap_or("DevOps & Schema Audit");
    let mut out = format!("# {title}\n\n");
    let _ = writeln!(
        out,
        "- **Kind:** `{}` | **Items:** {} | **Unpinned:** {} | **Secrets:** {} | **Security Risks:** {}\n",
        info.devops_kind,
        info.item_count,
        info.unpinned_images.len(),
        info.secret_findings.len(),
        info.security_findings.len()
    );
    out.push_str("| Name | Kind | Image / Type | Detail | Risk |\n| :--- | :--- | :--- | :--- | :--- |\n");
    for p in &info.preview_items {
        let _ = writeln!(
            out,
            "| `{}` | `{}` | `{}` | {} | {} |",
            p.name.replace('|', "\\|"),
            p.item_kind,
            p.image_or_type.as_deref().unwrap_or("-"),
            p.detail.as_deref().unwrap_or("-"),
            p.risk.as_deref().unwrap_or("ok")
        );
    }
    out
}

fn encode_html_report(doc: &DevopsDoc, info: &DevopsInfo) -> String {
    let svg = render_devops_svg(doc, info);
    let title = doc.title.as_deref().unwrap_or("DevOps & Schema Report");
    let mut rows = String::new();
    for p in &info.preview_items {
        let _ = writeln!(
            rows,
            "<tr><td><code>{}</code></td><td>{}</td><td><code>{}</code></td><td>{}</td><td>{}</td></tr>",
            xml_escape(&p.name),
            xml_escape(&p.item_kind),
            xml_escape(p.image_or_type.as_deref().unwrap_or("-")),
            xml_escape(p.detail.as_deref().unwrap_or("-")),
            xml_escape(p.risk.as_deref().unwrap_or("ok"))
        );
    }
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{}</title>\
<style>body{{font-family:system-ui,sans-serif;background:#0b1120;color:#e2e8f0;margin:24px}}\
table{{width:100%;border-collapse:collapse;margin-top:16px}}th,td{{border-bottom:1px solid #1e293b;padding:8px;text-align:left;font-size:13px}}\
code{{color:#38bdf8}}</style></head><body>{svg}<table><thead><tr><th>Name</th><th>Kind</th><th>Image / Type</th><th>Detail</th><th>Risk</th></tr></thead><tbody>{rows}</tbody></table></body></html>",
        xml_escape(title)
    )
}

// ---------------------------------------------------------------------------
// Dark-Slate Architecture, IaC & Schema Dependency Graph SVG Renderer
// ---------------------------------------------------------------------------

#[expect(
    clippy::too_many_lines,
    reason = "SVG DevOps architecture and schema audit dashboard renderer"
)]
pub(crate) fn render_devops_svg(doc: &DevopsDoc, info: &DevopsInfo) -> String {
    let mut svg = String::with_capacity(8192);
    svg.push_str("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 960 560\" width=\"960\" height=\"560\">");
    svg.push_str("<rect width=\"960\" height=\"560\" rx=\"14\" fill=\"#0b1120\"/>");
    svg.push_str("<rect x=\"1\" y=\"1\" width=\"958\" height=\"558\" rx=\"13\" fill=\"none\" stroke=\"#1e293b\" stroke-width=\"1.5\"/>");

    let badge = info.devops_kind.to_uppercase();
    let title = doc.title.as_deref().unwrap_or("Cloud, DevOps & Schema");
    let _ = writeln!(
        svg,
        "<rect x=\"24\" y=\"20\" width=\"108\" height=\"26\" rx=\"6\" fill=\"#6366f1\" fill-opacity=\"0.22\" stroke=\"#818cf8\" stroke-width=\"1\"/>\
<text x=\"78\" y=\"37\" text-anchor=\"middle\" font-family=\"ui-monospace,monospace\" font-size=\"11\" font-weight=\"700\" fill=\"#c7d2fe\">{}</text>",
        xml_escape(&badge)
    );
    let _ = writeln!(
        svg,
        "<text x=\"144\" y=\"39\" font-family=\"ui-sans-serif,system-ui,sans-serif\" font-size=\"18\" font-weight=\"700\" fill=\"#f8fafc\">{}</text>",
        xml_escape(&truncate_str(title, 42))
    );

    let sub = format!(
        "{} items | {} unpinned | {} secrets | {} security risks | {} deps",
        info.item_count,
        info.unpinned_images.len(),
        info.secret_findings.len(),
        info.security_findings.len(),
        info.dependencies.len()
    );
    let _ = writeln!(
        svg,
        "<text id=\"devops-metrics-badge\" x=\"24\" y=\"64\" font-family=\"ui-monospace,monospace\" font-size=\"11.5\" fill=\"#94a3b8\">{}</text>",
        xml_escape(&sub)
    );

    let (pill_col, pill_txt, pill_lbl) = if !info.secret_findings.is_empty() {
        ("#ef4444", "#fca5a5", format!("{} SECRETS", info.secret_findings.len()))
    } else if !info.security_findings.is_empty() || !info.unpinned_images.is_empty() {
        ("#f59e0b", "#fcd34d", "HARDEN NEEDED".to_owned())
    } else {
        ("#10b981", "#6ee7b7", "HARDENED OK".to_owned())
    };
    let _ = writeln!(
        svg,
        "<rect x=\"780\" y=\"20\" width=\"156\" height=\"26\" rx=\"6\" fill=\"{pill_col}\" fill-opacity=\"0.16\" stroke=\"{pill_col}\" stroke-width=\"1\"/>\
<text x=\"858\" y=\"37\" text-anchor=\"middle\" font-family=\"ui-monospace,monospace\" font-size=\"11\" font-weight=\"700\" fill=\"{pill_txt}\">{}</text>",
        xml_escape(&pill_lbl)
    );

    svg.push_str("<g id=\"devops-diagram\">");
    svg.push_str("<rect x=\"24\" y=\"82\" width=\"912\" height=\"424\" rx=\"10\" fill=\"#0f172a\" stroke=\"#1e293b\" stroke-width=\"1\"/>");
    let hdr = match info.devops_kind.as_str() {
        "container" => "CONTAINER STAGES & COMPOSE SERVICE TOPOLOGY",
        "k8s" => "KUBERNETES WORKLOADS, SERVICES & SECURITY CONTEXT",
        "iac" => "TERRAFORM HCL INFRASTRUCTURE RESOURCE GRAPH",
        "api" => "API ENDPOINTS, GRAPHQL TYPES & PROTOBUF SCHEMAS",
        "ci" => "GITHUB ACTIONS WORKFLOW JOBS & SUPPLY CHAIN",
        _ => "HELM CHART VALUES & DEPLOYMENT PROFILE",
    };
    let _ = writeln!(
        svg,
        "<text x=\"40\" y=\"104\" font-family=\"ui-sans-serif,system-ui,sans-serif\" font-size=\"11\" font-weight=\"600\" fill=\"#94a3b8\">{}</text>",
        xml_escape(hdr)
    );

    for (idx, p) in info.preview_items.iter().take(10).enumerate() {
        let y = 118.0 + (idx as f64) * 36.0;
        let (accent, badge_lbl) = match p.risk.as_deref() {
            Some("secret" | "privileged") => ("#f87171", p.risk.as_deref().unwrap_or("RISK").to_ascii_uppercase()),
            Some(r) => ("#fbbf24", r.to_ascii_uppercase()),
            None => ("#34d399", "OK".to_owned()),
        };
        let img = p.image_or_type.as_deref().unwrap_or("-");
        let det = p.detail.as_deref().unwrap_or("-");
        let _ = writeln!(
            svg,
            "<rect x=\"40\" y=\"{y:.1}\" width=\"880\" height=\"29\" rx=\"6\" fill=\"#1e293b\" fill-opacity=\"0.55\" stroke=\"{accent}\" stroke-opacity=\"0.45\" stroke-width=\"1\"/>\
<rect x=\"40\" y=\"{y:.1}\" width=\"5\" height=\"29\" rx=\"2\" fill=\"{accent}\"/>\
<text x=\"56\" y=\"{:.1}\" font-family=\"ui-monospace,monospace\" font-size=\"11.5\" font-weight=\"600\" fill=\"#f8fafc\">[{}] {}</text>\
<text x=\"470\" y=\"{:.1}\" font-family=\"ui-monospace,monospace\" font-size=\"10.5\" fill=\"#94a3b8\">{}</text>\
<text x=\"775\" y=\"{:.1}\" font-family=\"ui-monospace,monospace\" font-size=\"10\" fill=\"#64748b\">{}</text>\
<text x=\"908\" y=\"{:.1}\" text-anchor=\"end\" font-family=\"ui-monospace,monospace\" font-size=\"10.5\" font-weight=\"700\" fill=\"{accent}\">{}</text>",
            y + 18.5,
            xml_escape(&truncate_str(&p.item_kind, 12)),
            xml_escape(&truncate_str(&p.name, 30)),
            y + 18.5,
            xml_escape(&truncate_str(img, 32)),
            y + 18.5,
            xml_escape(&truncate_str(det, 18)),
            y + 18.5,
            xml_escape(&badge_lbl),
        );
    }
    if !info.dependencies.is_empty() {
        let _ = writeln!(
            svg,
            "<text x=\"40\" y=\"496\" font-family=\"ui-monospace,monospace\" font-size=\"10.5\" fill=\"#38bdf8\">DEPS: {}</text>",
            xml_escape(&truncate_str(&info.dependencies.join("  |  "), 84))
        );
    }
    svg.push_str("</g>");

    svg.push_str("<g id=\"devops-audit-bar\">");
    let _ = writeln!(
        svg,
        "<text x=\"24\" y=\"536\" font-family=\"ui-monospace,monospace\" font-size=\"10.5\" fill=\"#64748b\">KIND: {} | ITEMS: {}</text>",
        xml_escape(&info.devops_kind),
        info.item_count
    );
    let _ = writeln!(
        svg,
        "<text x=\"936\" y=\"536\" text-anchor=\"end\" font-family=\"ui-monospace,monospace\" font-size=\"10.5\" fill=\"#94a3b8\">UNPINNED {} | SECRETS {} | RISKS {}</text>",
        info.unpinned_images.len(),
        info.secret_findings.len(),
        info.security_findings.len()
    );
    svg.push_str("</g></svg>\n");
    svg
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn yaml_scalar_to_string(v: &YamlValue) -> String {
    match v {
        YamlValue::String(s) => s.clone(),
        YamlValue::Number(n) => n.to_string(),
        YamlValue::Bool(b) => b.to_string(),
        YamlValue::Null => String::new(),
        other => serde_json::to_string(other).unwrap_or_default(),
    }
}

fn to_pascal_ident(s: &str) -> String {
    let mut out = String::new();
    for part in s.split(|c: char| !c.is_ascii_alphanumeric()) {
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            out.push(first.to_ascii_uppercase());
            out.extend(chars);
        }
    }
    if out.is_empty() || out.as_bytes()[0].is_ascii_digit() {
        format!("Item{out}")
    } else {
        out
    }
}

fn csv_cell(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\"").replace(['\r', '\n'], " "))
    } else {
        s.to_owned()
    }
}

fn unique_key(base: &str, seen: &mut BTreeSet<String>) -> String {
    if seen.insert(base.to_owned()) {
        return base.to_owned();
    }
    let mut idx = 2usize;
    loop {
        let candidate = format!("{base}_{idx}");
        if seen.insert(candidate.clone()) {
            return candidate;
        }
        idx += 1;
    }
}

fn sanitize_env_key(s: &str) -> String {
    let cleaned: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .take(48)
        .collect();
    let trimmed = cleaned.trim_matches('_');
    if trimmed.is_empty() || trimmed.as_bytes()[0].is_ascii_digit() {
        format!("ENV_{trimmed}")
    } else {
        trimmed.to_owned()
    }
}

fn sanitize_slug(s: &str) -> String {
    let cleaned: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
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
