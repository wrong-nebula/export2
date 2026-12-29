//! Model Context Protocol (MCP) JSON-RPC 2.0 server over stdio (`export2 mcp`).
//!
//! Exposes `export2-core` inspection, single-file conversion, parallel batch conversion,
//! YAML recipe execution, and format capability discovery to AI agents.

use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

use anyhow::Result;
use export2_core::{
    AssetPolicy, ExecutionMode, Format, MatchFilter, Operation, OutputSpec, ProcessOptions, Recipe,
    Rgba, Rule, check_path, concat_videos, contact_sheet, detect_video_scenes, diff_files,
    export_cmaf_dash_hls, export_hls_ladder, export_video_sprites_vtt, inspect_file,
    measure_video_quality, merge_academic, merge_archives, merge_bio, merge_cad,
    merge_data_to_xlsx, merge_devops, merge_documents_to_pdf, merge_finance, merge_geo,
    merge_localizations, merge_logs, merge_med, merge_ml, merge_music, merge_network, merge_game,
    merge_security, merge_telemetry, merge_web, pack_atlas,
    probe_video_accel,
    process_file_with_options_and_progress, run_recipe_with_options, split_video_segments,
    transcode_video_chunked,
};
use serde_json::{Value, json};

const PROTOCOL_VERSION: &str = "2024-11-05";

/// Runs the Export² MCP server over newline-delimited JSON-RPC 2.0 on stdin/stdout.
pub fn run_stdio() -> Result<()> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = stdin.lock();
    let mut writer = io::BufWriter::new(stdout.lock());

    while let Some(raw) = read_message(&mut reader)? {
        if raw.trim().is_empty() {
            continue;
        }
        let parsed: Value = match serde_json::from_str(&raw) {
            Ok(val) => val,
            Err(err) => {
                write_message(
                    &mut writer,
                    &json_rpc_error(&Value::Null, -32700, &format!("Parse error: {err}")),
                )?;
                continue;
            }
        };

        if let Some(reply) = handle_request(&parsed) {
            write_message(&mut writer, &reply)?;
        }
    }

    Ok(())
}

const MAX_MCP_CONTENT_LENGTH: usize = 16 * 1024 * 1024;

fn read_message<R: BufRead>(reader: &mut R) -> io::Result<Option<String>> {
    let mut first = String::new();
    let n = reader.read_line(&mut first)?;
    if n == 0 {
        return Ok(None);
    }

    // Support LSP-style Content-Length framing as well as newline-delimited JSON-RPC.
    if first.to_ascii_lowercase().starts_with("content-length:") {
        let len_str = first
            .split_once(':')
            .map_or("", |(_, v)| v.trim());
        let content_len: usize = len_str.parse().map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("invalid MCP Content-Length header: `{len_str}`"),
            )
        })?;
        if content_len > MAX_MCP_CONTENT_LENGTH {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("MCP Content-Length {content_len} exceeds 16 MiB cap"),
            ));
        }
        let mut header_line = String::new();
        loop {
            header_line.clear();
            let read = reader.read_line(&mut header_line)?;
            if read == 0 || header_line == "\r\n" || header_line == "\n" {
                break;
            }
        }
        let mut buf = vec![0u8; content_len];
        reader.read_exact(&mut buf)?;
        return Ok(Some(String::from_utf8_lossy(&buf).into_owned()));
    }

    Ok(Some(first))
}

fn write_message<W: Write>(writer: &mut W, payload: &Value) -> io::Result<()> {
    let line = serde_json::to_string(payload)?;
    writer.write_all(line.as_bytes())?;
    writer.write_all(b"\n")?;
    writer.flush()
}

fn handle_request(req: &Value) -> Option<Value> {
    let id = req.get("id").cloned();
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");
    let params = req.get("params").cloned().unwrap_or(Value::Null);

    // Notifications (no `id`) do not receive responses.
    let id = id?;

    let response = match method {
        "initialize" => {
            let client_ver = params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or(PROTOCOL_VERSION);
            json_rpc_ok(
                &id,
                &json!({
                    "protocolVersion": client_ver,
                    "capabilities": {
                        "tools": {}
                    },
                    "serverInfo": {
                        "name": "export2",
                        "version": env!("CARGO_PKG_VERSION")
                    }
                }),
            )
        }
        "ping" => json_rpc_ok(&id, &json!({})),
        "tools/list" => json_rpc_ok(&id, &json!({ "tools": tool_definitions() })),
        "tools/call" => {
            let name = params
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            match call_tool(name, &args) {
                Ok(data) => {
                    let text = serde_json::to_string_pretty(&data)
                        .unwrap_or_else(|_| data.to_string());
                    json_rpc_ok(
                        &id,
                        &json!({
                            "content": [{ "type": "text", "text": text }],
                            "structuredContent": data,
                            "isError": false
                        }),
                    )
                }
                Err(err) => json_rpc_ok(
                    &id,
                    &json!({
                        "content": [{ "type": "text", "text": err }],
                        "isError": true
                    }),
                ),
            }
        }
        other => json_rpc_error(&id, -32601, &format!("Method not found: {other}")),
    };

    Some(response)
}

fn call_tool(name: &str, args: &Value) -> Result<Value, String> {
    match name {
        "inspect_file" => tool_inspect_file(args),
        "convert_file" => tool_convert_file(args),
        "batch_convert" => tool_batch_convert(args),
        "run_recipe" => tool_run_recipe(args),
        "check_assets" => tool_check_assets(args),
        "diff_assets" => tool_diff_assets(args),
        "pack_atlas" => tool_pack_atlas(args),
        "contact_sheet" => tool_contact_sheet(args),
        "list_formats" => Ok(tool_list_formats()),
        "video_accel_probe" => Ok(tool_video_accel_probe()),
        "video_concat" => tool_video_concat(args),
        "video_hls" => tool_video_hls(args),
        "video_split" => tool_video_split(args),
        "video_diff" => tool_video_diff(args),
        "video_scenes" => tool_video_scenes(args),
        "video_sprites_vtt" => tool_video_sprites_vtt(args),
        "video_chunked_transcode" => tool_video_chunked_transcode(args),
        "photo_metadata" => tool_photo_metadata(args),
        "doc_merge" => tool_doc_merge(args),
        "data_convert" => tool_data_convert(args),
        "data_merge" => tool_data_merge(args),
        "loc_convert" => tool_loc_convert(args),
        "loc_merge" => tool_loc_merge(args),
        "geo_convert" => tool_geo_convert(args),
        "geo_merge" => tool_geo_merge(args),
        "bio_convert" => tool_bio_convert(args),
        "bio_merge" => tool_bio_merge(args),
        "cad_convert" => tool_cad_convert(args),
        "cad_merge" => tool_cad_merge(args),
        "music_convert" => tool_music_convert(args),
        "music_merge" => tool_music_merge(args),
        "archive_convert" => tool_archive_convert(args),
        "archive_merge" => tool_archive_merge(args),
        "web_convert" => tool_web_convert(args),
        "web_merge" => tool_web_merge(args),
        "log_convert" => tool_log_convert(args),
        "log_merge" => tool_log_merge(args),
        "sec_convert" => tool_sec_convert(args),
        "sec_merge" => tool_sec_merge(args),
        "net_convert" => tool_net_convert(args),
        "net_merge" => tool_net_merge(args),
        "devops_convert" => tool_devops_convert(args),
        "devops_merge" => tool_devops_merge(args),
        "fin_convert" => tool_fin_convert(args),
        "fin_merge" => tool_fin_merge(args),
        "acad_convert" => tool_acad_convert(args),
        "acad_merge" => tool_acad_merge(args),
        "ml_convert" => tool_ml_convert(args),
        "ml_merge" => tool_ml_merge(args),
        "med_convert" => tool_med_convert(args),
        "med_merge" => tool_med_merge(args),
        "game_convert" => tool_game_convert(args),
        "game_merge" => tool_game_merge(args),
        "telemetry_convert" => tool_telemetry_convert(args),
        "telemetry_merge" => tool_telemetry_merge(args),
        other => Err(format!("Unknown tool: {other}")),
    }
}

fn tool_inspect_file(args: &Value) -> Result<Value, String> {
    let path = require_str(args, "path")?;
    let info = inspect_file(Path::new(path)).map_err(|e| e.to_string())?;
    serde_json::to_value(&info).map_err(|e| e.to_string())
}

fn tool_convert_file(args: &Value) -> Result<Value, String> {
    let input = PathBuf::from(require_str(args, "input")?);
    let output = PathBuf::from(require_str(args, "output")?);
    let target_format = args
        .get("format")
        .and_then(Value::as_str)
        .map(str::parse::<Format>)
        .transpose()
        .map_err(|e| e.to_string())?;
    let quality = args
        .get("quality")
        .and_then(Value::as_u64)
        .map(|q| q.clamp(1, 100) as u8);
    let ops = parse_ops(args.get("ops"))?;
    let options = ProcessOptions {
        allow_exec: false,
        max_jobs: None,
        skip_existing: false,
        atomic_write: args.get("atomic_write").and_then(Value::as_bool).unwrap_or(true),
        timeout_secs: args.get("timeout_secs").and_then(Value::as_u64),
        video_threads: args
            .get("threads")
            .and_then(Value::as_u64)
            .map(|t| t.clamp(1, 64) as u32),
    };

    let processed = process_file_with_options_and_progress(
        &input,
        &output,
        &ops,
        target_format,
        quality,
        options,
        None,
    )
    .map_err(|e| e.to_string())?;

    Ok(json!({
        "input": input.display().to_string(),
        "output": output.display().to_string(),
        "source_format": processed.source_format,
        "output_format": processed.output_format,
        "input_bytes": processed.before.byte_size,
        "output_bytes": processed.after.byte_size,
        "applied_ops": processed.applied_ops,
        "elapsed_ms": processed.elapsed_ms,
        "after": processed.after,
    }))
}

fn tool_batch_convert(args: &Value) -> Result<Value, String> {
    let input = PathBuf::from(require_str(args, "input")?);
    let output_dir = PathBuf::from(require_str(args, "output_dir")?);
    let target_format = args
        .get("format")
        .and_then(Value::as_str)
        .map(str::parse::<Format>)
        .transpose()
        .map_err(|e| e.to_string())?;
    let quality = args
        .get("quality")
        .and_then(Value::as_u64)
        .map(|q| q.clamp(1, 100) as u8);
    let glob = args.get("glob").and_then(Value::as_str).map(str::to_owned);
    let dry_run = args
        .get("dry_run")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let ops = parse_ops(args.get("ops"))?;

    let recipe = Recipe {
        name: "MCP Batch Convert".to_owned(),
        description: None,
        vars: std::collections::BTreeMap::new(),
        rules: vec![Rule {
            name: "batch".to_owned(),
            when: MatchFilter {
                glob,
                formats: Vec::new(),
                ..Default::default()
            },
            ops,
            export: OutputSpec {
                format: target_format,
                filename: None,
                subdir: None,
                quality,
            },
            exports: Vec::new(),
        }],
    };
    let mode = if dry_run {
        ExecutionMode::DryRun
    } else {
        ExecutionMode::Apply
    };
    let options = parse_process_options(args);
    let report =
        run_recipe_with_options(&recipe, &input, &output_dir, mode, options).map_err(|e| e.to_string())?;
    serde_json::to_value(&report).map_err(|e| e.to_string())
}

fn tool_run_recipe(args: &Value) -> Result<Value, String> {
    let input = PathBuf::from(require_str(args, "input")?);
    let output_dir = PathBuf::from(require_str(args, "output_dir")?);
    let dry_run = args
        .get("dry_run")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let recipe = if let Some(yaml) = args.get("recipe_yaml").and_then(Value::as_str) {
        Recipe::from_yaml_str(yaml).map_err(|e| e.to_string())?
    } else if let Some(path) = args.get("recipe_path").and_then(Value::as_str) {
        Recipe::from_file(Path::new(path)).map_err(|e| e.to_string())?
    } else {
        return Err("provide either `recipe_path` or `recipe_yaml`".to_owned());
    };

    let mode = if dry_run {
        ExecutionMode::DryRun
    } else {
        ExecutionMode::Apply
    };
    let options = parse_process_options(args);
    let report =
        run_recipe_with_options(&recipe, &input, &output_dir, mode, options).map_err(|e| e.to_string())?;
    serde_json::to_value(&report).map_err(|e| e.to_string())
}

fn parse_process_options(args: &Value) -> ProcessOptions {
    ProcessOptions {
        allow_exec: false,
        max_jobs: args
            .get("jobs")
            .and_then(Value::as_u64)
            .map(|n| n.clamp(1, 64) as usize),
        skip_existing: args
            .get("skip_existing")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        atomic_write: args
            .get("atomic_write")
            .and_then(Value::as_bool)
            .unwrap_or(true),
        timeout_secs: args.get("timeout_secs").and_then(Value::as_u64),
        video_threads: args
            .get("threads")
            .and_then(Value::as_u64)
            .map(|t| t.clamp(1, 64) as u32),
    }
}

#[expect(clippy::too_many_lines, reason = "maps all declarative AssetPolicy fields from JSON arguments")]
fn tool_check_assets(args: &Value) -> Result<Value, String> {
    let input = PathBuf::from(require_str(args, "input")?);
    let fix = args.get("fix").and_then(Value::as_bool).unwrap_or(false);
    let policy = AssetPolicy {
        max_bytes: args
            .get("max_bytes")
            .and_then(Value::as_u64)
            .map(|n| n as usize),
        max_width: args
            .get("max_width")
            .and_then(Value::as_u64)
            .map(|n| n as u32),
        max_height: args
            .get("max_height")
            .and_then(Value::as_u64)
            .map(|n| n as u32),
        forbid_hidden_layers: args
            .get("forbid_hidden_layers")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        forbid_animations: args
            .get("forbid_animations")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        max_triangles: args
            .get("max_triangles")
            .and_then(Value::as_u64)
            .map(|n| n as usize),
        max_pages: args
            .get("max_pages")
            .and_then(Value::as_u64)
            .map(|n| n as usize),
        forbid_author_metadata: args
            .get("forbid_author_metadata")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        max_rows: args
            .get("max_rows")
            .and_then(Value::as_u64)
            .map(|n| n as usize),
        forbid_pii: args
            .get("forbid_pii")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        forbid_missing_translations: args
            .get("forbid_missing_translations")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        forbid_placeholder_mismatches: args
            .get("forbid_placeholder_mismatches")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        forbid_secrets: args
            .get("forbid_secrets")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        max_vertices: args
            .get("max_vertices")
            .and_then(Value::as_u64)
            .map(|n| n as usize),
        forbid_invalid_coords: args
            .get("forbid_invalid_coords")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        max_coord_decimals: args
            .get("max_coord_decimals")
            .and_then(Value::as_u64)
            .and_then(|n| u8::try_from(n).ok()),
        min_bio_quality: args
            .get("min_bio_quality")
            .and_then(Value::as_u64)
            .and_then(|n| u8::try_from(n).ok()),
        max_ambiguous_pct: args
            .get("max_ambiguous_pct")
            .and_then(Value::as_u64)
            .and_then(|n| u8::try_from(n).ok()),
        forbid_water_hetatm: args
            .get("forbid_water_hetatm")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        max_cad_entities: args
            .get("max_cad_entities")
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok()),
        max_cad_width_mm: args.get("max_cad_width_mm").and_then(Value::as_f64),
        min_cad_feature_mm: args.get("min_cad_feature_mm").and_then(Value::as_f64),
        max_music_polyphony: args
            .get("max_music_polyphony")
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok()),
        max_music_notes: args
            .get("max_music_notes")
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok()),
        forbid_unsafe_archive_paths: args
            .get("forbid_unsafe_archive_paths")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        forbid_archive_junk: args
            .get("forbid_archive_junk")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        max_archive_entries: args
            .get("max_archive_entries")
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok()),
        forbid_archive_executables: args
            .get("forbid_archive_executables")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        max_archive_expansion_ratio: args
            .get("max_archive_expansion_ratio")
            .and_then(Value::as_f64),
        forbid_web_pii: args
            .get("forbid_web_pii")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        forbid_web_tracking: args
            .get("forbid_web_tracking")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        max_web_items: args
            .get("max_web_items")
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok()),
        forbid_web_auth_fail: args
            .get("forbid_web_auth_fail")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        max_web_p95_ms: args.get("max_web_p95_ms").and_then(Value::as_f64),
        forbid_log_pii: args
            .get("forbid_log_pii")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        max_log_errors: args
            .get("max_log_errors")
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok()),
        max_log_p95_ms: args.get("max_log_p95_ms").and_then(Value::as_f64),
        max_log_entries: args
            .get("max_log_entries")
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok()),
        forbid_private_keys: args
            .get("forbid_private_keys")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        forbid_expired_certs: args
            .get("forbid_expired_certs")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        forbid_weak_alg: args
            .get("forbid_weak_alg")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        forbid_copyleft: args
            .get("forbid_copyleft")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        require_valid_chain: args
            .get("require_valid_chain")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        forbid_insecure_ports: args
            .get("forbid_insecure_ports")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        forbid_net_ips: args
            .get("forbid_net_ips")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        max_net_records: args
            .get("max_net_records")
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok()),
        forbid_unpinned_images: args
            .get("forbid_unpinned_images")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        forbid_devops_secrets: args
            .get("forbid_devops_secrets")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        require_hardened_devops: args
            .get("require_hardened_devops")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        forbid_cyclic_devops_deps: args
            .get("forbid_cyclic_devops_deps")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        forbid_fin_pii: args
            .get("forbid_fin_pii")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        require_balanced_ledger: args
            .get("require_balanced_ledger")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        forbid_fin_duplicates: args
            .get("forbid_fin_duplicates")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        forbid_fin_invalid_ids: args
            .get("forbid_fin_invalid_ids")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        forbid_acad_invalid_ids: args
            .get("forbid_acad_invalid_ids")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        forbid_acad_drafts: args
            .get("forbid_acad_drafts")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        forbid_acad_missing_doi: args
            .get("forbid_acad_missing_doi")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        forbid_acad_broken_citations: args
            .get("forbid_acad_broken_citations")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        forbid_ml_pii: args
            .get("forbid_ml_pii")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        forbid_ml_nan: args
            .get("forbid_ml_nan")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        forbid_ml_pickle: args
            .get("forbid_ml_pickle")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        max_ml_vram_mb: args.get("max_ml_vram_mb").and_then(Value::as_f64),
        forbid_hipaa_phi: args
            .get("forbid_hipaa_phi")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        forbid_med_abnormal: args
            .get("forbid_med_abnormal")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        forbid_dicom_private_tags: args
            .get("forbid_dicom_private_tags")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        forbid_game_hidden_layers: args
            .get("forbid_game_hidden_layers")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        forbid_game_missing_refs: args
            .get("forbid_game_missing_refs")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        max_game_frames: args
            .get("max_game_frames")
            .and_then(Value::as_u64)
            .map(|n| n as usize),
        forbid_telem_errors: args
            .get("forbid_telem_errors")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        forbid_telem_gps_pii: args
            .get("forbid_telem_gps_pii")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        forbid_robot_invalid_joints: args
            .get("forbid_robot_invalid_joints")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    };
    let report = check_path(&input, &policy, fix).map_err(|e| e.to_string())?;
    serde_json::to_value(&report).map_err(|e| e.to_string())
}

fn tool_diff_assets(args: &Value) -> Result<Value, String> {
    let before = PathBuf::from(require_str(args, "before")?);
    let after = PathBuf::from(require_str(args, "after")?);
    let heatmap = args
        .get("heatmap")
        .and_then(Value::as_str)
        .map(PathBuf::from);
    let diff = diff_files(&before, &after, heatmap.as_deref()).map_err(|e| e.to_string())?;
    serde_json::to_value(&diff).map_err(|e| e.to_string())
}

fn tool_pack_atlas(args: &Value) -> Result<Value, String> {
    let inputs = require_path_list(args, "inputs")?;
    let output = PathBuf::from(require_str(args, "output")?);
    let manifest = args
        .get("manifest")
        .and_then(Value::as_str)
        .map(PathBuf::from);
    let padding = args.get("padding").and_then(Value::as_u64).unwrap_or(4) as u32;
    let max_width = args.get("max_width").and_then(Value::as_u64).unwrap_or(2048) as u32;
    let res = pack_atlas(&inputs, &output, manifest.as_deref(), padding, max_width)
        .map_err(|e| e.to_string())?;
    serde_json::to_value(&res).map_err(|e| e.to_string())
}

fn tool_contact_sheet(args: &Value) -> Result<Value, String> {
    let inputs = require_path_list(args, "inputs")?;
    let output = PathBuf::from(require_str(args, "output")?);
    let columns = args.get("columns").and_then(Value::as_u64).unwrap_or(4) as u32;
    let cell_size = args.get("cell_size").and_then(Value::as_u64).unwrap_or(192) as u32;
    let gap = args.get("gap").and_then(Value::as_u64).unwrap_or(12) as u32;
    let bg = args
        .get("background")
        .and_then(Value::as_str)
        .unwrap_or("#f5f4f0")
        .parse::<Rgba>()
        .map_err(|e| e.to_string())?;
    let (w, h) =
        contact_sheet(&inputs, &output, columns, cell_size, gap, bg).map_err(|e| e.to_string())?;
    Ok(json!({ "output": output.display().to_string(), "width": w, "height": h, "count": inputs.len() }))
}

fn require_path_list(args: &Value, key: &str) -> Result<Vec<PathBuf>, String> {
    let arr = args
        .get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| format!("missing required string array `{key}`"))?;
    let mut out = Vec::with_capacity(arr.len());
    for v in arr {
        let s = v
            .as_str()
            .ok_or_else(|| format!("every entry in `{key}` must be a string path"))?;
        out.push(PathBuf::from(s));
    }
    Ok(out)
}

fn tool_video_accel_probe() -> Value {
    let accel = probe_video_accel();
    serde_json::to_value(accel).unwrap_or_else(|_| json!({ "ffmpegAvailable": false }))
}

fn tool_video_concat(args: &Value) -> Result<Value, String> {
    let inputs: Vec<PathBuf> = args
        .get("inputs")
        .and_then(Value::as_array)
        .ok_or_else(|| "missing `inputs` array".to_owned())?
        .iter()
        .filter_map(Value::as_str)
        .map(PathBuf::from)
        .collect();
    let output = PathBuf::from(require_str(args, "output")?);
    let transition = args.get("transition").and_then(Value::as_str);
    let duration = args
        .get("duration")
        .and_then(Value::as_f64)
        .unwrap_or(0.5) as f32;
    let log = concat_videos(&inputs, &output, transition, duration).map_err(|e| e.to_string())?;
    Ok(json!({ "output": output.display().to_string(), "clips": inputs.len(), "log": log }))
}

fn tool_video_hls(args: &Value) -> Result<Value, String> {
    let input = PathBuf::from(require_str(args, "input")?);
    let output_dir = PathBuf::from(require_str(args, "output_dir")?);
    let seg_secs = args
        .get("segment_secs")
        .and_then(Value::as_u64)
        .unwrap_or(4) as u32;
    let cmaf = args.get("cmaf").and_then(Value::as_bool).unwrap_or(false);
    if cmaf {
        let rep = export_cmaf_dash_hls(&input, &output_dir, seg_secs).map_err(|e| e.to_string())?;
        serde_json::to_value(rep).map_err(|e| e.to_string())
    } else {
        let rep = export_hls_ladder(&input, &output_dir, seg_secs).map_err(|e| e.to_string())?;
        serde_json::to_value(rep).map_err(|e| e.to_string())
    }
}

fn tool_video_split(args: &Value) -> Result<Value, String> {
    let input = PathBuf::from(require_str(args, "input")?);
    let output_dir = PathBuf::from(require_str(args, "output_dir")?);
    let seg_secs = args
        .get("segment_secs")
        .and_then(Value::as_u64)
        .unwrap_or(10) as u32;
    let parts = split_video_segments(&input, &output_dir, seg_secs).map_err(|e| e.to_string())?;
    Ok(json!({ "segments": parts, "count": parts.len() }))
}

fn tool_video_diff(args: &Value) -> Result<Value, String> {
    let reference = PathBuf::from(require_str(args, "reference")?);
    let distorted = PathBuf::from(require_str(args, "distorted")?);
    let metrics = measure_video_quality(&reference, &distorted).map_err(|e| e.to_string())?;
    serde_json::to_value(metrics).map_err(|e| e.to_string())
}

fn tool_video_scenes(args: &Value) -> Result<Value, String> {
    let input = PathBuf::from(require_str(args, "input")?);
    let output_dir = PathBuf::from(require_str(args, "output_dir")?);
    let threshold = args
        .get("threshold")
        .and_then(Value::as_f64)
        .unwrap_or(0.3) as f32;
    let max_frames = args
        .get("max_frames")
        .and_then(Value::as_u64)
        .unwrap_or(24) as usize;
    let rep =
        detect_video_scenes(&input, &output_dir, threshold, max_frames).map_err(|e| e.to_string())?;
    serde_json::to_value(rep).map_err(|e| e.to_string())
}

fn tool_video_sprites_vtt(args: &Value) -> Result<Value, String> {
    let input = PathBuf::from(require_str(args, "input")?);
    let output_dir = PathBuf::from(require_str(args, "output_dir")?);
    let interval = args
        .get("interval_secs")
        .and_then(Value::as_f64)
        .unwrap_or(2.0) as f32;
    let cols = args.get("columns").and_then(Value::as_u64).unwrap_or(5) as u32;
    let width = args
        .get("thumb_width")
        .and_then(Value::as_u64)
        .unwrap_or(160) as u32;
    let rep = export_video_sprites_vtt(&input, &output_dir, interval, cols, width)
        .map_err(|e| e.to_string())?;
    serde_json::to_value(rep).map_err(|e| e.to_string())
}

fn tool_video_chunked_transcode(args: &Value) -> Result<Value, String> {
    let input = PathBuf::from(require_str(args, "input")?);
    let output = PathBuf::from(require_str(args, "output")?);
    let chunk_secs = args
        .get("chunk_secs")
        .and_then(Value::as_u64)
        .unwrap_or(30) as u32;
    let jobs = args.get("jobs").and_then(Value::as_u64).unwrap_or(4) as usize;
    let quality = args
        .get("quality")
        .and_then(Value::as_u64)
        .map(|q| q.clamp(1, 100) as u8);
    let ops = parse_ops(args.get("ops"))?;
    let rep = transcode_video_chunked(&input, &output, chunk_secs, jobs, &ops, quality)
        .map_err(|e| e.to_string())?;
    serde_json::to_value(rep).map_err(|e| e.to_string())
}

fn tool_photo_metadata(args: &Value) -> Result<Value, String> {
    let path = require_str(args, "path")?;
    let info = inspect_file(Path::new(path)).map_err(|e| e.to_string())?;
    Ok(json!({
        "path": path,
        "format": info.format,
        "width": info.width,
        "height": info.height,
        "byte_size": info.byte_size,
        "photo": info.photo,
    }))
}

fn tool_doc_merge(args: &Value) -> Result<Value, String> {
    let inputs = require_path_list(args, "inputs")?;
    let output = PathBuf::from(require_str(args, "output")?);
    let mut bufs = Vec::with_capacity(inputs.len());
    for p in &inputs {
        bufs.push(std::fs::read(p).map_err(|e| format!("reading {}: {e}", p.display()))?);
    }
    let refs: Vec<(&[u8], Option<&Path>)> = bufs
        .iter()
        .zip(inputs.iter())
        .map(|(b, p)| (b.as_slice(), Some(p.as_path())))
        .collect();
    let merged = merge_documents_to_pdf(&refs).map_err(|e| e.to_string())?;
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&output, &merged).map_err(|e| e.to_string())?;
    Ok(json!({
        "output": output.display().to_string(),
        "input_count": inputs.len(),
        "output_bytes": merged.len(),
    }))
}

fn tool_data_convert(args: &Value) -> Result<Value, String> {
    let input = PathBuf::from(require_str(args, "input")?);
    let output = PathBuf::from(require_str(args, "output")?);
    let target_format = args
        .get("format")
        .and_then(Value::as_str)
        .map(str::parse::<Format>)
        .transpose()
        .map_err(|e| e.to_string())?;
    let mut ops = Vec::new();
    if let Some(cols) = args.get("select").and_then(Value::as_array) {
        let list: Vec<String> = cols
            .iter()
            .filter_map(Value::as_str)
            .map(ToOwned::to_owned)
            .collect();
        if !list.is_empty() {
            ops.push(Operation::DataSelectColumns { columns: list });
        }
    }
    if let Some(col) = args.get("filter_column").and_then(Value::as_str) {
        ops.push(Operation::DataFilter {
            column: col.to_owned(),
            cmp: args
                .get("filter_op")
                .and_then(Value::as_str)
                .unwrap_or("eq")
                .to_owned(),
            value: args
                .get("filter_value")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
        });
    }
    if let Some(col) = args.get("sort").and_then(Value::as_str) {
        ops.push(Operation::DataSort {
            column: col.to_owned(),
            descending: args.get("desc").and_then(Value::as_bool).unwrap_or(false),
        });
    }
    if args.get("dedupe").and_then(Value::as_bool).unwrap_or(false) {
        ops.push(Operation::DataDedupe { columns: None });
    }
    if let Some(limit) = args.get("limit").and_then(Value::as_u64) {
        ops.push(Operation::DataLimit {
            offset: args.get("offset").and_then(Value::as_u64).unwrap_or(0) as usize,
            limit: limit as usize,
        });
    }
    if args.get("mask_pii").and_then(Value::as_bool).unwrap_or(false) {
        ops.push(Operation::DataMaskPii { columns: None });
    }
    let processed = export2_core::process_file(&input, &output, &ops, target_format, None)
        .map_err(|e| e.to_string())?;
    Ok(json!({
        "input": input.display().to_string(),
        "output": output.display().to_string(),
        "source_format": processed.source_format,
        "output_format": processed.output_format,
        "input_bytes": processed.before.byte_size,
        "output_bytes": processed.after.byte_size,
        "applied_ops": processed.applied_ops,
        "data": processed.after.data,
    }))
}

fn tool_data_merge(args: &Value) -> Result<Value, String> {
    let inputs = require_path_list(args, "inputs")?;
    let output = PathBuf::from(require_str(args, "output")?);
    let mut bufs = Vec::with_capacity(inputs.len());
    for p in &inputs {
        bufs.push(std::fs::read(p).map_err(|e| format!("reading {}: {e}", p.display()))?);
    }
    let refs: Vec<(&[u8], Option<&Path>)> = bufs
        .iter()
        .zip(inputs.iter())
        .map(|(b, p)| (b.as_slice(), Some(p.as_path())))
        .collect();
    let merged = merge_data_to_xlsx(&refs).map_err(|e| e.to_string())?;
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&output, &merged).map_err(|e| e.to_string())?;
    Ok(json!({
        "output": output.display().to_string(),
        "input_count": inputs.len(),
        "output_bytes": merged.len(),
    }))
}

fn tool_loc_convert(args: &Value) -> Result<Value, String> {
    let input = PathBuf::from(require_str(args, "input")?);
    let output = PathBuf::from(require_str(args, "output")?);
    let target_format = args
        .get("format")
        .and_then(Value::as_str)
        .map(str::parse::<Format>)
        .transpose()
        .map_err(|e| e.to_string())?;
    let mut ops = Vec::new();
    if args.get("dedupe").and_then(Value::as_bool).unwrap_or(false) {
        ops.push(Operation::LocDedupeKeys);
    }
    let locale = args.get("locale").and_then(Value::as_str).map(ToOwned::to_owned);
    let missing_only = args
        .get("missing_only")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let prefix = args.get("prefix").and_then(Value::as_str).map(ToOwned::to_owned);
    if locale.is_some() || missing_only || prefix.is_some() {
        ops.push(Operation::LocFilter {
            locale,
            missing_only,
            prefix,
        });
    }
    if args
        .get("fill_missing")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::LocFillMissing {
            fallback: args
                .get("fallback")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned),
        });
    }
    if let Some(style) = args.get("placeholders").and_then(Value::as_str) {
        ops.push(Operation::LocNormalizePlaceholders {
            style: style.to_owned(),
        });
    }
    if args
        .get("redact_secrets")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::LocRedactSecrets);
    }
    if args.get("sort").and_then(Value::as_bool).unwrap_or(false) {
        ops.push(Operation::LocSortKeys {
            descending: args.get("desc").and_then(Value::as_bool).unwrap_or(false),
        });
    }
    let res = process_file_with_options_and_progress(
        &input,
        &output,
        &ops,
        target_format,
        None,
        ProcessOptions::default(),
        None,
    )
    .map_err(|e| e.to_string())?;
    Ok(json!({
        "input": input.display().to_string(),
        "output": output.display().to_string(),
        "source_format": res.source_format,
        "output_format": res.output_format,
        "input_bytes": res.before.byte_size,
        "output_bytes": res.after.byte_size,
        "applied_ops": res.applied_ops,
        "localization_after": res.after.localization,
    }))
}

fn tool_loc_merge(args: &Value) -> Result<Value, String> {
    let inputs = require_path_list(args, "inputs")?;
    let output = PathBuf::from(require_str(args, "output")?);
    let target = args
        .get("format")
        .and_then(Value::as_str)
        .map(str::parse::<Format>)
        .transpose()
        .map_err(|e| e.to_string())?
        .or_else(|| {
            output
                .extension()
                .and_then(|e| e.to_str())
                .and_then(|e| e.parse::<Format>().ok())
        })
        .unwrap_or(Format::Xcstrings);
    let mut bufs = Vec::with_capacity(inputs.len());
    for p in &inputs {
        let bytes = std::fs::read(p).map_err(|e| format!("reading {}: {e}", p.display()))?;
        bufs.push(bytes);
    }
    let refs: Vec<(&[u8], Option<&Path>)> = bufs
        .iter()
        .zip(inputs.iter())
        .map(|(b, p)| (b.as_slice(), Some(p.as_path())))
        .collect();
    let merged = merge_localizations(&refs, target).map_err(|e| e.to_string())?;
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&output, &merged).map_err(|e| e.to_string())?;
    Ok(json!({
        "output": output.display().to_string(),
        "format": target,
        "input_count": inputs.len(),
        "output_bytes": merged.len(),
    }))
}

fn tool_geo_convert(args: &Value) -> Result<Value, String> {
    let input = PathBuf::from(require_str(args, "input")?);
    let output = PathBuf::from(require_str(args, "output")?);
    let target_format = args
        .get("format")
        .and_then(Value::as_str)
        .map(str::parse::<Format>)
        .transpose()
        .map_err(|e| e.to_string())?;
    let mut ops = Vec::new();
    if args.get("rewind").and_then(Value::as_bool).unwrap_or(false) {
        ops.push(Operation::GeoRewind);
    }
    if let Some(tol) = args.get("simplify_m").and_then(Value::as_f64) {
        ops.push(Operation::GeoSimplify { tolerance_m: tol });
    }
    if let Some(dec) = args
        .get("decimals")
        .and_then(Value::as_u64)
        .and_then(|n| u8::try_from(n).ok())
    {
        ops.push(Operation::GeoRoundPrecision { decimals: dec });
    }
    if let Some(bbox) = args.get("clip_bbox").and_then(Value::as_array)
        && bbox.len() == 4
        && let (Some(a), Some(b), Some(c), Some(d)) = (
            bbox[0].as_f64(),
            bbox[1].as_f64(),
            bbox[2].as_f64(),
            bbox[3].as_f64(),
        )
    {
        ops.push(Operation::GeoClipBbox {
            min_lon: a,
            min_lat: b,
            max_lon: c,
            max_lat: d,
        });
    }
    let gtype = args
        .get("geometry_type")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    let pkey = args
        .get("property_key")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    let pval = args
        .get("property_value")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    if gtype.is_some() || pkey.is_some() || pval.is_some() {
        ops.push(Operation::GeoFilter {
            geometry_type: gtype,
            property_key: pkey,
            property_value: pval,
        });
    }
    if let Some(keep) = args.get("keep_properties").and_then(Value::as_array) {
        let keys: Vec<String> = keep
            .iter()
            .filter_map(Value::as_str)
            .map(ToOwned::to_owned)
            .collect();
        ops.push(Operation::GeoStripProperties {
            keep_keys: (!keys.is_empty()).then_some(keys),
        });
    }
    if args
        .get("strip_metadata")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::StripMetadata);
    }
    let res = process_file_with_options_and_progress(
        &input,
        &output,
        &ops,
        target_format,
        None,
        ProcessOptions::default(),
        None,
    )
    .map_err(|e| e.to_string())?;
    Ok(json!({
        "input": input.display().to_string(),
        "output": output.display().to_string(),
        "source_format": res.source_format,
        "output_format": res.output_format,
        "input_bytes": res.before.byte_size,
        "output_bytes": res.after.byte_size,
        "applied_ops": res.applied_ops,
        "geo_after": res.after.geo,
    }))
}

fn tool_geo_merge(args: &Value) -> Result<Value, String> {
    let inputs = require_path_list(args, "inputs")?;
    let output = PathBuf::from(require_str(args, "output")?);
    let target = args
        .get("format")
        .and_then(Value::as_str)
        .map(str::parse::<Format>)
        .transpose()
        .map_err(|e| e.to_string())?
        .or_else(|| {
            output
                .extension()
                .and_then(|e| e.to_str())
                .and_then(|e| e.parse::<Format>().ok())
        })
        .unwrap_or(Format::Geojson);
    let mut bufs = Vec::with_capacity(inputs.len());
    for p in &inputs {
        let bytes = std::fs::read(p).map_err(|e| format!("reading {}: {e}", p.display()))?;
        bufs.push(bytes);
    }
    let refs: Vec<(&[u8], Option<&Path>)> = bufs
        .iter()
        .zip(inputs.iter())
        .map(|(b, p)| (b.as_slice(), Some(p.as_path())))
        .collect();
    let merged = merge_geo(&refs, target).map_err(|e| e.to_string())?;
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&output, &merged).map_err(|e| e.to_string())?;
    Ok(json!({
        "output": output.display().to_string(),
        "format": target,
        "input_count": inputs.len(),
        "output_bytes": merged.len(),
    }))
}

fn tool_bio_convert(args: &Value) -> Result<Value, String> {
    let input = PathBuf::from(require_str(args, "input")?);
    let output = PathBuf::from(require_str(args, "output")?);
    let target_format = args
        .get("format")
        .and_then(Value::as_str)
        .map(str::parse::<Format>)
        .transpose()
        .map_err(|e| e.to_string())?;
    let mut ops = Vec::new();
    if args.get("revcomp").and_then(Value::as_bool).unwrap_or(false) {
        ops.push(Operation::BioReverseComplement);
    }
    if let Some(to_rna) = args.get("to_rna").and_then(Value::as_bool) {
        ops.push(Operation::BioTranscribe { to_rna });
    }
    if let Some(frame) = args
        .get("translate_frame")
        .and_then(Value::as_u64)
        .and_then(|n| u8::try_from(n).ok())
    {
        ops.push(Operation::BioTranslate { frame });
    }
    if let Some(min_phred) = args
        .get("trim_phred")
        .and_then(Value::as_u64)
        .and_then(|n| u8::try_from(n).ok())
    {
        ops.push(Operation::BioTrimQuality { min_phred });
    }
    let min_len = args
        .get("min_len")
        .and_then(Value::as_u64)
        .map(|n| n as usize);
    let max_len = args
        .get("max_len")
        .and_then(Value::as_u64)
        .map(|n| n as usize);
    if min_len.is_some() || max_len.is_some() {
        ops.push(Operation::BioFilterLength {
            min_len: min_len.unwrap_or(1),
            max_len,
        });
    }
    if let Some(min_qual) = args.get("min_qual").and_then(Value::as_f64) {
        ops.push(Operation::BioFilterQuality { min_qual });
    }
    if args
        .get("strip_hetatm")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::BioStripHetatm);
    }
    if args.get("center").and_then(Value::as_bool).unwrap_or(false) {
        ops.push(Operation::BioCenterMolecule);
    }
    if args
        .get("strip_metadata")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::BioStripMetadata);
    }
    if let Some(min_aa) = args.get("find_orfs").and_then(Value::as_u64) {
        ops.push(Operation::BioFindOrfs {
            min_aa: min_aa as usize,
        });
    }
    let res = process_file_with_options_and_progress(
        &input,
        &output,
        &ops,
        target_format,
        None,
        ProcessOptions::default(),
        None,
    )
    .map_err(|e| e.to_string())?;
    Ok(json!({
        "input": input.display().to_string(),
        "output": output.display().to_string(),
        "source_format": res.source_format,
        "output_format": res.output_format,
        "input_bytes": res.before.byte_size,
        "output_bytes": res.after.byte_size,
        "applied_ops": res.applied_ops,
        "bio_after": res.after.bio,
    }))
}

fn tool_bio_merge(args: &Value) -> Result<Value, String> {
    let inputs = require_path_list(args, "inputs")?;
    let output = PathBuf::from(require_str(args, "output")?);
    let target = args
        .get("format")
        .and_then(Value::as_str)
        .map(str::parse::<Format>)
        .transpose()
        .map_err(|e| e.to_string())?
        .or_else(|| {
            output
                .extension()
                .and_then(|e| e.to_str())
                .and_then(|e| e.parse::<Format>().ok())
        })
        .unwrap_or(Format::Fasta);
    let mut bufs = Vec::with_capacity(inputs.len());
    for p in &inputs {
        let bytes = std::fs::read(p).map_err(|e| format!("reading {}: {e}", p.display()))?;
        bufs.push(bytes);
    }
    let refs: Vec<(&[u8], Option<&Path>)> = bufs
        .iter()
        .zip(inputs.iter())
        .map(|(b, p)| (b.as_slice(), Some(p.as_path())))
        .collect();
    let merged = merge_bio(&refs, target).map_err(|e| e.to_string())?;
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&output, &merged).map_err(|e| e.to_string())?;
    Ok(json!({
        "output": output.display().to_string(),
        "format": target,
        "input_count": inputs.len(),
        "output_bytes": merged.len(),
    }))
}

#[expect(
    clippy::too_many_lines,
    reason = "maps all 9 CAD/PCB/CAM operation arguments onto export2-core"
)]
fn tool_cad_convert(args: &Value) -> Result<Value, String> {
    let input = PathBuf::from(require_str(args, "input")?);
    let output = PathBuf::from(require_str(args, "output")?);
    let target = args
        .get("format")
        .and_then(Value::as_str)
        .map(str::parse::<Format>)
        .transpose()
        .map_err(|e| e.to_string())?
        .or_else(|| {
            output
                .extension()
                .and_then(|e| e.to_str())
                .and_then(|e| e.parse::<Format>().ok())
        });

    let mut ops = Vec::new();
    if let Some(factor) = args.get("scale").and_then(Value::as_f64) {
        ops.push(Operation::CadScale { factor });
    }
    if let Some(margin_mm) = args.get("normalize_origin_mm").and_then(Value::as_f64) {
        ops.push(Operation::CadNormalizeOrigin { margin_mm });
    } else if args
        .get("normalize_origin")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::CadNormalizeOrigin { margin_mm: 0.0 });
    }
    if let Some(pattern) = args.get("filter_layer").and_then(Value::as_str) {
        ops.push(Operation::CadFilterLayer {
            pattern: pattern.to_owned(),
            keep: true,
        });
    }
    if let Some(pattern) = args.get("strip_layer").and_then(Value::as_str) {
        ops.push(Operation::CadFilterLayer {
            pattern: pattern.to_owned(),
            keep: false,
        });
    }
    if let Some(layer_name) = args.get("flatten_layers").and_then(Value::as_str) {
        ops.push(Operation::CadFlattenLayers {
            layer_name: layer_name.to_owned(),
        });
    } else if args
        .get("flatten_layers")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::CadFlattenLayers {
            layer_name: "0".to_owned(),
        });
    }
    if args
        .get("optimize_toolpath")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::CadOptimizeToolpath);
    }
    if let Some(tolerance_mm) = args.get("simplify_mm").and_then(Value::as_f64) {
        ops.push(Operation::CadSimplify { tolerance_mm });
    }
    if let Some(distance_mm) = args.get("offset_mm").and_then(Value::as_f64) {
        ops.push(Operation::CadOffset { distance_mm });
    }
    if let (Some(cols), Some(rows)) = (
        args.get("panel_cols").and_then(Value::as_u64),
        args.get("panel_rows").and_then(Value::as_u64),
    ) {
        let spacing_mm = args
            .get("panel_spacing_mm")
            .and_then(Value::as_f64)
            .unwrap_or(2.0);
        ops.push(Operation::CadPanelize {
            cols: usize::try_from(cols).unwrap_or(2).clamp(1, 32),
            rows: usize::try_from(rows).unwrap_or(2).clamp(1, 32),
            spacing_mm,
        });
    }
    if let Some(depth_mm) = args.get("extrude_mm").and_then(Value::as_f64) {
        ops.push(Operation::CadExtrude { depth_mm });
    }
    if let Some(axis) = args.get("mirror").and_then(Value::as_str) {
        ops.push(Operation::CadMirror {
            axis: axis.to_owned(),
        });
    }
    if let Some(angle_deg) = args.get("rotate_deg").and_then(Value::as_f64) {
        ops.push(Operation::CadRotate { angle_deg });
    }

    let res = process_file_with_options_and_progress(
        &input,
        &output,
        &ops,
        target,
        None,
        ProcessOptions::default(),
        None,
    )
    .map_err(|e| e.to_string())?;
    Ok(json!({
        "input": input.display().to_string(),
        "output": output.display().to_string(),
        "source_format": res.source_format,
        "output_format": res.output_format,
        "input_bytes": res.before.byte_size,
        "output_bytes": res.after.byte_size,
        "applied_ops": res.applied_ops,
        "cad_after": res.after.cad,
    }))
}

fn tool_cad_merge(args: &Value) -> Result<Value, String> {
    let inputs = require_path_list(args, "inputs")?;
    let output = PathBuf::from(require_str(args, "output")?);
    let target = args
        .get("format")
        .and_then(Value::as_str)
        .map(str::parse::<Format>)
        .transpose()
        .map_err(|e| e.to_string())?
        .or_else(|| {
            output
                .extension()
                .and_then(|e| e.to_str())
                .and_then(|e| e.parse::<Format>().ok())
        })
        .unwrap_or(Format::Dxf);
    let mut named = Vec::with_capacity(inputs.len());
    for p in &inputs {
        let bytes = std::fs::read(p).map_err(|e| format!("reading {}: {e}", p.display()))?;
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("layer.dxf")
            .to_owned();
        named.push((name, bytes));
    }
    let merged = merge_cad(&named, target).map_err(|e| e.to_string())?;
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&output, &merged).map_err(|e| e.to_string())?;
    Ok(json!({
        "output": output.display().to_string(),
        "format": target,
        "input_count": inputs.len(),
        "output_bytes": merged.len(),
    }))
}

#[expect(
    clippy::too_many_lines,
    reason = "maps all 8 symbolic music operation arguments onto export2-core"
)]
fn tool_music_convert(args: &Value) -> Result<Value, String> {
    let input = PathBuf::from(require_str(args, "input")?);
    let output = PathBuf::from(require_str(args, "output")?);
    let target = args
        .get("format")
        .and_then(Value::as_str)
        .map(str::parse::<Format>)
        .transpose()
        .map_err(|e| e.to_string())?
        .or_else(|| {
            output
                .extension()
                .and_then(|e| e.to_str())
                .and_then(|e| e.parse::<Format>().ok())
        });

    let mut ops = Vec::new();
    if let Some(st) = args.get("transpose").and_then(Value::as_i64) {
        ops.push(Operation::MusicTranspose {
            semitones: st.clamp(-48, 48) as i8,
        });
    }
    let bpm = args.get("bpm").and_then(Value::as_f64);
    let tempo_scale = args.get("tempo_scale").and_then(Value::as_f64);
    if bpm.is_some() || tempo_scale.is_some() {
        ops.push(Operation::MusicTempo {
            bpm,
            scale: tempo_scale,
        });
    }
    if let Some(grid) = args.get("quantize").and_then(Value::as_u64) {
        let strength = args
            .get("quantize_strength")
            .and_then(Value::as_f64)
            .unwrap_or(1.0);
        ops.push(Operation::MusicQuantize {
            grid_divisions: u16::try_from(grid).unwrap_or(16),
            strength,
        });
    }
    if let Some(target_vel) = args.get("normalize_velocity").and_then(Value::as_u64) {
        ops.push(Operation::MusicVelocityNormalize {
            target: u8::try_from(target_vel).unwrap_or(96).clamp(1, 127),
            min_vel: 32,
            max_vel: 120,
        });
    }
    let keep_tracks: Vec<String> = args
        .get("keep_tracks")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let strip_tracks: Vec<String> = args
        .get("strip_tracks")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let strip_percussion = args
        .get("strip_percussion")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if !keep_tracks.is_empty() || !strip_tracks.is_empty() || strip_percussion {
        ops.push(Operation::MusicFilterTracks {
            keep_tracks,
            strip_tracks,
            strip_percussion,
        });
    }
    if args.get("trim_start_beats").is_some() || args.get("trim_end_beats").is_some() {
        ops.push(Operation::MusicTrim {
            start_beats: args
                .get("trim_start_beats")
                .and_then(Value::as_f64)
                .unwrap_or(0.0),
            end_beats: args.get("trim_end_beats").and_then(Value::as_f64),
        });
    }
    if let Some(timing_ms) = args.get("humanize_ms").and_then(Value::as_f64) {
        let velocity_range = args
            .get("humanize_vel")
            .and_then(Value::as_u64)
            .and_then(|v| u8::try_from(v).ok())
            .unwrap_or(10);
        ops.push(Operation::MusicHumanize {
            timing_ms,
            velocity_range,
        });
    }
    if args
        .get("merge_tracks")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::MusicMerge);
    }
    if let Some(amount) = args.get("swing").and_then(Value::as_f64) {
        let grid_divisions = args
            .get("swing_grid")
            .and_then(Value::as_u64)
            .and_then(|v| u16::try_from(v).ok())
            .unwrap_or(8);
        ops.push(Operation::MusicSwing {
            amount,
            grid_divisions,
        });
    }
    if let Some(direction) = args.get("arpeggiate").and_then(Value::as_str) {
        let step_divisions = args
            .get("arpeggiate_grid")
            .and_then(Value::as_u64)
            .and_then(|v| u16::try_from(v).ok())
            .unwrap_or(16);
        ops.push(Operation::MusicArpeggiate {
            step_divisions,
            direction: direction.to_owned(),
        });
    }

    let res = process_file_with_options_and_progress(
        &input,
        &output,
        &ops,
        target,
        None,
        ProcessOptions::default(),
        None,
    )
    .map_err(|e| e.to_string())?;
    Ok(json!({
        "input": input.display().to_string(),
        "output": output.display().to_string(),
        "source_format": res.source_format,
        "output_format": res.output_format,
        "input_bytes": res.before.byte_size,
        "output_bytes": res.after.byte_size,
        "applied_ops": res.applied_ops,
        "music_after": res.after.music,
    }))
}

fn tool_music_merge(args: &Value) -> Result<Value, String> {
    let inputs = require_path_list(args, "inputs")?;
    let output = PathBuf::from(require_str(args, "output")?);
    let target = args
        .get("format")
        .and_then(Value::as_str)
        .map(str::parse::<Format>)
        .transpose()
        .map_err(|e| e.to_string())?
        .or_else(|| {
            output
                .extension()
                .and_then(|e| e.to_str())
                .and_then(|e| e.parse::<Format>().ok())
        })
        .unwrap_or(Format::Midi);
    let mut loaded: Vec<(Format, Vec<u8>)> = Vec::with_capacity(inputs.len());
    for p in &inputs {
        let bytes = std::fs::read(p).map_err(|e| format!("reading {}: {e}", p.display()))?;
        let fmt = Format::detect(Some(p), &bytes).map_err(|e| e.to_string())?;
        loaded.push((fmt, bytes));
    }
    let slices: Vec<(Format, &[u8])> = loaded.iter().map(|(f, b)| (*f, b.as_slice())).collect();
    let merged = merge_music(&slices, target).map_err(|e| e.to_string())?;
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&output, &merged).map_err(|e| e.to_string())?;
    Ok(json!({
        "output": output.display().to_string(),
        "format": target,
        "input_count": inputs.len(),
        "output_bytes": merged.len(),
    }))
}

fn infer_archive_output_format(output: &Path) -> Option<Format> {
    if let Some(fname) = output.file_name().and_then(|n| n.to_str()) {
        let lower = fname.to_ascii_lowercase();
        if lower.ends_with(".tar.gz")
            || Path::new(&lower)
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("tgz"))
        {
            return Some(Format::TarGz);
        }
    }
    output
        .extension()
        .and_then(|e| e.to_str())
        .and_then(|e| e.parse::<Format>().ok())
}

#[expect(
    clippy::too_many_lines,
    reason = "maps all 8 symbolic archive operation arguments onto export2-core"
)]
fn tool_archive_convert(args: &Value) -> Result<Value, String> {
    let input = PathBuf::from(require_str(args, "input")?);
    let output = PathBuf::from(require_str(args, "output")?);
    let target = args
        .get("format")
        .and_then(Value::as_str)
        .map(str::parse::<Format>)
        .transpose()
        .map_err(|e| e.to_string())?
        .or_else(|| infer_archive_output_format(&output));

    let mut ops = Vec::new();
    let include: Vec<String> = args
        .get("include")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let exclude: Vec<String> = args
        .get("exclude")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let strip_junk = args
        .get("strip_junk")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if !include.is_empty() || !exclude.is_empty() || strip_junk {
        ops.push(Operation::ArchiveFilter {
            include,
            exclude,
            strip_junk,
        });
    }
    let strip_prefix = args
        .get("strip_prefix")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let strip_components = args
        .get("strip_components")
        .and_then(Value::as_u64)
        .and_then(|n| u8::try_from(n).ok());
    if strip_prefix.is_some() || strip_components.is_some() {
        ops.push(Operation::ArchiveStripPrefix {
            prefix: strip_prefix,
            levels: strip_components.unwrap_or(1),
        });
    }
    if let Some(prefix) = args.get("add_prefix").and_then(Value::as_str) {
        ops.push(Operation::ArchiveAddPrefix {
            prefix: prefix.to_owned(),
        });
    }
    let dedupe = args.get("dedupe").and_then(Value::as_bool).unwrap_or(false);
    let dedupe_content = args
        .get("dedupe_content")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if dedupe || dedupe_content {
        ops.push(Operation::ArchiveDedupe {
            by_content: dedupe_content,
        });
    }
    if args
        .get("normalize")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::ArchiveNormalize {
            sort_entries: true,
            zero_timestamps: true,
            sanitize_paths: true,
        });
    }
    let flatten = args
        .get("flatten")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let flatten_sep = args
        .get("flatten_sep")
        .and_then(Value::as_str)
        .map(str::to_owned);
    if flatten || flatten_sep.is_some() {
        ops.push(Operation::ArchiveFlatten {
            separator: flatten_sep,
        });
    }
    if args
        .get("manifest")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::ArchiveManifest {
            include_sha256: true,
        });
    }
    if let Some(from) = args.get("rename_from").and_then(Value::as_str)
        && !from.is_empty()
    {
        let to = args
            .get("rename_to")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        ops.push(Operation::ArchiveRename {
            from: from.to_owned(),
            to,
        });
    }
    if let Some(mode_val) = args.get("chmod") {
        let mode = if let Some(s) = mode_val.as_str() {
            let trimmed = s.trim().trim_start_matches("0o").trim_start_matches("0O");
            u32::from_str_radix(trimmed, 8).map_err(|_| format!("invalid octal chmod `{s}`"))?
        } else if let Some(n) = mode_val.as_u64() {
            u32::try_from(n).unwrap_or(0o644)
        } else {
            0o644
        };
        let pattern = args
            .get("chmod_pattern")
            .and_then(Value::as_str)
            .map(str::to_owned);
        ops.push(Operation::ArchiveChmod { pattern, mode });
    }
    if let Some(level) = args
        .get("level")
        .and_then(Value::as_u64)
        .and_then(|n| u8::try_from(n).ok())
    {
        ops.push(Operation::ArchiveRecompress { level: level.min(9) });
    }

    let res = process_file_with_options_and_progress(
        &input,
        &output,
        &ops,
        target,
        None,
        ProcessOptions::default(),
        None,
    )
    .map_err(|e| e.to_string())?;
    Ok(json!({
        "input": input.display().to_string(),
        "output": output.display().to_string(),
        "source_format": res.source_format,
        "output_format": res.output_format,
        "input_bytes": res.before.byte_size,
        "output_bytes": res.after.byte_size,
        "applied_ops": res.applied_ops,
        "archive_after": res.after.archive,
    }))
}

fn tool_archive_merge(args: &Value) -> Result<Value, String> {
    let inputs = require_path_list(args, "inputs")?;
    let output = PathBuf::from(require_str(args, "output")?);
    let target = args
        .get("format")
        .and_then(Value::as_str)
        .map(str::parse::<Format>)
        .transpose()
        .map_err(|e| e.to_string())?
        .or_else(|| infer_archive_output_format(&output))
        .unwrap_or(Format::Zip);
    let mut loaded: Vec<(String, Vec<u8>)> = Vec::with_capacity(inputs.len());
    for p in &inputs {
        let bytes = std::fs::read(p).map_err(|e| format!("reading {}: {e}", p.display()))?;
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("archive.zip")
            .to_owned();
        loaded.push((name, bytes));
    }
    let slices: Vec<(&str, &[u8])> = loaded
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let merged = merge_archives(&slices, target).map_err(|e| e.to_string())?;
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&output, &merged).map_err(|e| e.to_string())?;
    Ok(json!({
        "output": output.display().to_string(),
        "format": target,
        "input_count": inputs.len(),
        "output_bytes": merged.len(),
    }))
}

#[expect(
    clippy::too_many_lines,
    reason = "maps all 8 symbolic web/mail operation arguments onto export2-core"
)]
fn tool_web_convert(args: &Value) -> Result<Value, String> {
    let input = PathBuf::from(require_str(args, "input")?);
    let output = PathBuf::from(require_str(args, "output")?);
    let target = args
        .get("format")
        .and_then(Value::as_str)
        .map(str::parse::<Format>)
        .transpose()
        .map_err(|e| e.to_string())?
        .or_else(|| {
            output
                .extension()
                .and_then(|e| e.to_str())
                .and_then(|e| e.parse::<Format>().ok())
        });

    let mut ops = Vec::new();
    if args
        .get("redact_pii")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::WebRedactPii {
            redact_emails: args
                .get("redact_emails")
                .and_then(Value::as_bool)
                .unwrap_or(true),
            redact_tokens: args
                .get("redact_tokens")
                .and_then(Value::as_bool)
                .unwrap_or(true),
            redact_ips: args
                .get("redact_ips")
                .and_then(Value::as_bool)
                .unwrap_or(true),
        });
    }
    let strip_headers: Vec<String> = args
        .get("strip_headers")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let strip_tracking = args
        .get("strip_tracking")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if !strip_headers.is_empty() || strip_tracking {
        ops.push(Operation::WebStripHeaders {
            headers: strip_headers,
            strip_tracking,
        });
    }
    let keep_mime: Vec<String> = args
        .get("keep_mime")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    if args
        .get("strip_attachments")
        .and_then(Value::as_bool)
        .unwrap_or(false)
        || !keep_mime.is_empty()
    {
        ops.push(Operation::WebStripAttachments { keep_mime });
    }
    let query = args.get("query").and_then(Value::as_str).map(str::to_owned);
    let sender_or_domain = args
        .get("sender_or_domain")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let min_status = args
        .get("min_status")
        .and_then(Value::as_u64)
        .and_then(|n| u16::try_from(n).ok());
    let max_status = args
        .get("max_status")
        .and_then(Value::as_u64)
        .and_then(|n| u16::try_from(n).ok());
    if query.is_some()
        || sender_or_domain.is_some()
        || min_status.is_some()
        || max_status.is_some()
    {
        ops.push(Operation::WebFilter {
            query,
            sender_or_domain,
            min_status,
            max_status,
        });
    }
    if args.get("dedupe").and_then(Value::as_bool).unwrap_or(false) {
        ops.push(Operation::WebDedupe {
            by_url_or_id: args
                .get("dedupe_by_url_or_id")
                .and_then(Value::as_bool)
                .unwrap_or(true),
        });
    }
    if let Some(by) = args.get("sort").and_then(Value::as_str) {
        ops.push(Operation::WebSort {
            by: by.to_owned(),
            descending: args
                .get("descending")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        });
    }
    if args
        .get("strip_html")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::WebStripHtml);
    }
    if let Some(limit) = args
        .get("limit")
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
    {
        ops.push(Operation::WebLimit { limit });
    }
    let canonicalize_urls = args
        .get("canonicalize_urls")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let strip_fragments = args
        .get("strip_fragments")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let force_https = args
        .get("force_https")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if canonicalize_urls || strip_fragments || force_https {
        ops.push(Operation::WebCanonicalizeUrls {
            strip_fragments,
            force_https,
        });
    }
    if args
        .get("extract_links")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::WebExtractLinks {
            unique_only: args
                .get("unique_links")
                .and_then(Value::as_bool)
                .unwrap_or(true),
        });
    }

    let res = process_file_with_options_and_progress(
        &input,
        &output,
        &ops,
        target,
        None,
        ProcessOptions::default(),
        None,
    )
    .map_err(|e| e.to_string())?;
    Ok(json!({
        "input": input.display().to_string(),
        "output": output.display().to_string(),
        "source_format": res.source_format,
        "output_format": res.output_format,
        "input_bytes": res.before.byte_size,
        "output_bytes": res.after.byte_size,
        "applied_ops": res.applied_ops,
        "web_after": res.after.web,
    }))
}

fn tool_web_merge(args: &Value) -> Result<Value, String> {
    let inputs = require_path_list(args, "inputs")?;
    let output = PathBuf::from(require_str(args, "output")?);
    let target = args
        .get("format")
        .and_then(Value::as_str)
        .map(str::parse::<Format>)
        .transpose()
        .map_err(|e| e.to_string())?
        .or_else(|| {
            output
                .extension()
                .and_then(|e| e.to_str())
                .and_then(|e| e.parse::<Format>().ok())
        })
        .unwrap_or(Format::Mbox);
    let mut loaded: Vec<(String, Vec<u8>)> = Vec::with_capacity(inputs.len());
    for p in &inputs {
        let bytes = std::fs::read(p).map_err(|e| format!("reading {}: {e}", p.display()))?;
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("feed.rss")
            .to_owned();
        loaded.push((name, bytes));
    }
    let slices: Vec<(&str, &[u8])> = loaded
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let merged = merge_web(&slices, target).map_err(|e| e.to_string())?;
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&output, &merged).map_err(|e| e.to_string())?;
    Ok(json!({
        "output": output.display().to_string(),
        "format": target,
        "input_count": inputs.len(),
        "output_bytes": merged.len(),
    }))
}

#[expect(
    clippy::too_many_lines,
    reason = "maps all 8 symbolic log/telemetry operation arguments onto export2-core"
)]
fn tool_log_convert(args: &Value) -> Result<Value, String> {
    let input = PathBuf::from(require_str(args, "input")?);
    let output = PathBuf::from(require_str(args, "output")?);
    let target = args
        .get("format")
        .and_then(Value::as_str)
        .map(str::parse::<Format>)
        .transpose()
        .map_err(|e| e.to_string())?
        .or_else(|| {
            output
                .extension()
                .and_then(|e| e.to_str())
                .and_then(|e| e.parse::<Format>().ok())
        });

    let mut ops = Vec::new();
    let min_severity = args
        .get("min_severity")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let service = args
        .get("service")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let query = args.get("query").and_then(Value::as_str).map(str::to_owned);
    let min_status = args
        .get("min_status")
        .and_then(Value::as_u64)
        .and_then(|n| u16::try_from(n).ok());
    let max_status = args
        .get("max_status")
        .and_then(Value::as_u64)
        .and_then(|n| u16::try_from(n).ok());
    if min_severity.is_some()
        || service.is_some()
        || query.is_some()
        || min_status.is_some()
        || max_status.is_some()
    {
        ops.push(Operation::LogFilter {
            min_severity,
            service,
            query,
            min_status,
            max_status,
        });
    }
    if args
        .get("redact_pii")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::LogRedactPii {
            redact_emails: args
                .get("redact_emails")
                .and_then(Value::as_bool)
                .unwrap_or(true),
            redact_tokens: args
                .get("redact_tokens")
                .and_then(Value::as_bool)
                .unwrap_or(true),
            redact_ips: args
                .get("redact_ips")
                .and_then(Value::as_bool)
                .unwrap_or(true),
        });
    }
    if args.get("dedupe").and_then(Value::as_bool).unwrap_or(false) {
        ops.push(Operation::LogDedupe);
    }
    if let Some(by) = args.get("sort").and_then(Value::as_str) {
        ops.push(Operation::LogSort {
            by: by.to_owned(),
            descending: args
                .get("descending")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        });
    }
    if let Some(offset_ms) = args.get("time_shift_ms").and_then(Value::as_i64) {
        ops.push(Operation::LogTimeShift { offset_ms });
    }
    let keep_fields: Vec<String> = args
        .get("keep_fields")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    if args
        .get("extract_fields")
        .and_then(Value::as_bool)
        .unwrap_or(false)
        || !keep_fields.is_empty()
    {
        ops.push(Operation::LogExtractFields { keep_fields });
    }
    if let Some(every_n) = args
        .get("sample")
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
    {
        ops.push(Operation::LogSample {
            every_n,
            keep_errors: args
                .get("keep_errors")
                .and_then(Value::as_bool)
                .unwrap_or(true),
        });
    }
    if let Some(limit) = args
        .get("limit")
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
    {
        ops.push(Operation::LogLimit { limit });
    }
    if let Some(bits) = args
        .get("anonymize_ip")
        .and_then(Value::as_u64)
        .and_then(|n| u8::try_from(n).ok())
    {
        ops.push(Operation::LogAnonymizeIp {
            ipv4_prefix_bits: bits,
        });
    } else if args
        .get("anonymize_ip")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::LogAnonymizeIp {
            ipv4_prefix_bits: 24,
        });
    }
    if let Some(tid) = args.get("correlate_trace").and_then(Value::as_str) {
        let trimmed = tid.trim();
        ops.push(Operation::LogCorrelateTrace {
            trace_id: if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("all") {
                None
            } else {
                Some(trimmed.to_owned())
            },
        });
    } else if args
        .get("correlate_trace")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::LogCorrelateTrace { trace_id: None });
    }
    if let Some(min_count) = args
        .get("cluster_patterns")
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
    {
        ops.push(Operation::LogClusterPatterns {
            min_count: min_count.max(1),
        });
    } else if args
        .get("cluster_patterns")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::LogClusterPatterns { min_count: 1 });
    }

    let res = process_file_with_options_and_progress(
        &input,
        &output,
        &ops,
        target,
        None,
        ProcessOptions::default(),
        None,
    )
    .map_err(|e| e.to_string())?;
    Ok(json!({
        "input": input.display().to_string(),
        "output": output.display().to_string(),
        "source_format": res.source_format,
        "output_format": res.output_format,
        "input_bytes": res.before.byte_size,
        "output_bytes": res.after.byte_size,
        "applied_ops": res.applied_ops,
        "log_after": res.after.log,
    }))
}

fn tool_log_merge(args: &Value) -> Result<Value, String> {
    let inputs = require_path_list(args, "inputs")?;
    let output = PathBuf::from(require_str(args, "output")?);
    let target = args
        .get("format")
        .and_then(Value::as_str)
        .map(str::parse::<Format>)
        .transpose()
        .map_err(|e| e.to_string())?
        .or_else(|| {
            output
                .extension()
                .and_then(|e| e.to_str())
                .and_then(|e| e.parse::<Format>().ok())
        })
        .unwrap_or(Format::Logfmt);
    let mut loaded: Vec<(String, Vec<u8>)> = Vec::with_capacity(inputs.len());
    for p in &inputs {
        let bytes = std::fs::read(p).map_err(|e| format!("reading {}: {e}", p.display()))?;
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("app.logfmt")
            .to_owned();
        loaded.push((name, bytes));
    }
    let slices: Vec<(&str, &[u8])> = loaded
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let merged = merge_logs(&slices, target).map_err(|e| e.to_string())?;
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&output, &merged).map_err(|e| e.to_string())?;
    Ok(json!({
        "output": output.display().to_string(),
        "format": target,
        "input_count": inputs.len(),
        "output_bytes": merged.len(),
    }))
}

#[expect(
    clippy::too_many_lines,
    reason = "maps all 8 symbolic security/PKI/SBOM operation arguments onto export2-core"
)]
fn tool_sec_convert(args: &Value) -> Result<Value, String> {
    let input = PathBuf::from(require_str(args, "input")?);
    let output = PathBuf::from(require_str(args, "output")?);
    let target = args
        .get("format")
        .and_then(Value::as_str)
        .map(str::parse::<Format>)
        .transpose()
        .map_err(|e| e.to_string())?
        .or_else(|| {
            output
                .extension()
                .and_then(|e| e.to_str())
                .and_then(|e| e.parse::<Format>().ok())
        });
    let mut ops = Vec::new();
    if args
        .get("strip_private_keys")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::SecStripPrivateKeys);
    }
    if args
        .get("filter_expired")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::SecFilterExpired {
            now_epoch_secs: args.get("now_epoch_secs").and_then(Value::as_i64),
        });
    }
    if args
        .get("redact_claims")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::SecRedactClaims);
    }
    if args.get("dedupe").and_then(Value::as_bool).unwrap_or(false) {
        ops.push(Operation::SecDedupe);
    }
    if let Some(by) = args.get("sort").and_then(Value::as_str) {
        ops.push(Operation::SecSort {
            by: by.to_owned(),
            descending: args
                .get("descending")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        });
    }
    if args
        .get("normalize")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::SecNormalize);
    }
    if args
        .get("order_chain")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::SecOrderChain);
    }
    let allow_license: Vec<String> = args
        .get("allow_license")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let deny_license: Vec<String> = args
        .get("deny_license")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    if !allow_license.is_empty() || !deny_license.is_empty() {
        ops.push(Operation::SecFilterLicense {
            allow: allow_license,
            deny: deny_license,
        });
    }
    let res = process_file_with_options_and_progress(
        &input,
        &output,
        &ops,
        target,
        None,
        ProcessOptions::default(),
        None,
    )
    .map_err(|e| e.to_string())?;
    Ok(json!({
        "input": input.display().to_string(),
        "output": output.display().to_string(),
        "source_format": res.source_format,
        "output_format": res.output_format,
        "input_bytes": res.before.byte_size,
        "output_bytes": res.after.byte_size,
        "applied_ops": res.applied_ops,
        "security_after": res.after.security,
    }))
}

fn tool_sec_merge(args: &Value) -> Result<Value, String> {
    let inputs = require_path_list(args, "inputs")?;
    let output = PathBuf::from(require_str(args, "output")?);
    let target = args
        .get("format")
        .and_then(Value::as_str)
        .map(str::parse::<Format>)
        .transpose()
        .map_err(|e| e.to_string())?
        .or_else(|| {
            output
                .extension()
                .and_then(|e| e.to_str())
                .and_then(|e| e.parse::<Format>().ok())
        })
        .unwrap_or(Format::Pem);
    let mut loaded: Vec<(String, Vec<u8>)> = Vec::with_capacity(inputs.len());
    for p in &inputs {
        let bytes = std::fs::read(p).map_err(|e| format!("reading {}: {e}", p.display()))?;
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("bundle.pem")
            .to_owned();
        loaded.push((name, bytes));
    }
    let slices: Vec<(&str, &[u8])> = loaded
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let merged = merge_security(&slices, target).map_err(|e| e.to_string())?;
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&output, &merged).map_err(|e| e.to_string())?;
    Ok(json!({
        "output": output.display().to_string(),
        "format": target,
        "input_count": inputs.len(),
        "output_bytes": merged.len(),
    }))
}

#[expect(
    clippy::too_many_lines,
    reason = "maps all 8 symbolic networking/packet operation arguments onto export2-core"
)]
fn tool_net_convert(args: &Value) -> Result<Value, String> {
    let input = PathBuf::from(require_str(args, "input")?);
    let output = PathBuf::from(require_str(args, "output")?);
    let target = args
        .get("format")
        .and_then(Value::as_str)
        .map(str::parse::<Format>)
        .transpose()
        .map_err(|e| e.to_string())?
        .or_else(|| {
            output
                .extension()
                .and_then(|e| e.to_str())
                .and_then(|e| e.parse::<Format>().ok())
        });
    let mut ops = Vec::new();
    let protocol = args
        .get("protocol")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let port = args
        .get("port")
        .and_then(Value::as_u64)
        .and_then(|n| u16::try_from(n).ok());
    let ip_or_host = args
        .get("ip_or_host")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let action = args
        .get("action")
        .and_then(Value::as_str)
        .map(str::to_owned);
    if protocol.is_some() || port.is_some() || ip_or_host.is_some() || action.is_some() {
        ops.push(Operation::NetFilter {
            protocol,
            port,
            ip_or_host,
            action,
        });
    }
    if let Some(bits) = args
        .get("anonymize_ip")
        .and_then(Value::as_u64)
        .and_then(|n| u8::try_from(n).ok())
    {
        ops.push(Operation::NetAnonymizeIp {
            ipv4_prefix_bits: bits,
        });
    }
    if args.get("dedupe").and_then(Value::as_bool).unwrap_or(false) {
        ops.push(Operation::NetDedupe);
    }
    if let Some(by) = args.get("sort").and_then(Value::as_str) {
        ops.push(Operation::NetSort {
            by: by.to_owned(),
            descending: args
                .get("descending")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        });
    }
    if args
        .get("strip_payload")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::NetStripPayload);
    }
    if let Some(limit) = args
        .get("limit")
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
    {
        ops.push(Operation::NetLimit { limit });
    }
    if let Some(expr) = args.get("bpf").and_then(Value::as_str)
        && !expr.trim().is_empty()
    {
        ops.push(Operation::NetFilterBpf {
            expr: expr.to_owned(),
        });
    }
    if args
        .get("extract_dns")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::NetExtractDns);
    }
    let res = process_file_with_options_and_progress(
        &input,
        &output,
        &ops,
        target,
        None,
        ProcessOptions::default(),
        None,
    )
    .map_err(|e| e.to_string())?;
    Ok(json!({
        "input": input.display().to_string(),
        "output": output.display().to_string(),
        "source_format": res.source_format,
        "output_format": res.output_format,
        "input_bytes": res.before.byte_size,
        "output_bytes": res.after.byte_size,
        "applied_ops": res.applied_ops,
        "network_after": res.after.network,
    }))
}

fn tool_net_merge(args: &Value) -> Result<Value, String> {
    let inputs = require_path_list(args, "inputs")?;
    let output = PathBuf::from(require_str(args, "output")?);
    let target = args
        .get("format")
        .and_then(Value::as_str)
        .map(str::parse::<Format>)
        .transpose()
        .map_err(|e| e.to_string())?
        .or_else(|| {
            output
                .extension()
                .and_then(|e| e.to_str())
                .and_then(|e| e.parse::<Format>().ok())
        })
        .unwrap_or(Format::Pcap);
    let mut loaded: Vec<(String, Vec<u8>)> = Vec::with_capacity(inputs.len());
    for p in &inputs {
        let bytes = std::fs::read(p).map_err(|e| format!("reading {}: {e}", p.display()))?;
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("capture.pcap")
            .to_owned();
        loaded.push((name, bytes));
    }
    let slices: Vec<(&str, &[u8])> = loaded
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let merged = merge_network(&slices, target).map_err(|e| e.to_string())?;
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&output, &merged).map_err(|e| e.to_string())?;
    Ok(json!({
        "output": output.display().to_string(),
        "format": target,
        "input_count": inputs.len(),
        "output_bytes": merged.len(),
    }))
}

fn tool_devops_convert(args: &Value) -> Result<Value, String> {
    let input = PathBuf::from(require_str(args, "input")?);
    let output = PathBuf::from(require_str(args, "output")?);
    let target = args
        .get("format")
        .and_then(Value::as_str)
        .map(str::parse::<Format>)
        .transpose()
        .map_err(|e| e.to_string())?
        .or_else(|| {
            output
                .extension()
                .and_then(|e| e.to_str())
                .and_then(|e| e.parse::<Format>().ok())
        });
    let mut ops = Vec::new();
    if let Some(tag) = args.get("pin_versions").and_then(Value::as_str) {
        ops.push(Operation::DevopsPinVersions {
            default_tag: tag.to_owned(),
        });
    } else if args
        .get("pin_versions")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::DevopsPinVersions {
            default_tag: "1.0.0".to_owned(),
        });
    }
    if args
        .get("redact_secrets")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::DevopsRedactSecrets);
    }
    if args
        .get("harden")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::DevopsHarden);
    }
    let kind = args.get("kind").and_then(Value::as_str).map(str::to_owned);
    let query = args.get("query").and_then(Value::as_str).map(str::to_owned);
    if kind.is_some() || query.is_some() {
        ops.push(Operation::DevopsFilter { kind, query });
    }
    if args.get("dedupe").and_then(Value::as_bool).unwrap_or(false) {
        ops.push(Operation::DevopsDedupe);
    }
    if let Some(by) = args.get("sort").and_then(Value::as_str) {
        ops.push(Operation::DevopsSort {
            by: by.to_owned(),
            descending: args
                .get("descending")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        });
    }
    if args
        .get("extract_images")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::DevopsExtractImages);
    }
    if args
        .get("validate_refs")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::DevopsValidateRefs);
    }
    let res = process_file_with_options_and_progress(
        &input,
        &output,
        &ops,
        target,
        None,
        ProcessOptions::default(),
        None,
    )
    .map_err(|e| e.to_string())?;
    Ok(json!({
        "input": input.display().to_string(),
        "output": output.display().to_string(),
        "source_format": res.source_format,
        "output_format": res.output_format,
        "input_bytes": res.before.byte_size,
        "output_bytes": res.after.byte_size,
        "applied_ops": res.applied_ops,
        "devops_after": res.after.devops,
    }))
}

fn tool_devops_merge(args: &Value) -> Result<Value, String> {
    let inputs = require_path_list(args, "inputs")?;
    let output = PathBuf::from(require_str(args, "output")?);
    let target = args
        .get("format")
        .and_then(Value::as_str)
        .map(str::parse::<Format>)
        .transpose()
        .map_err(|e| e.to_string())?
        .or_else(|| {
            output
                .extension()
                .and_then(|e| e.to_str())
                .and_then(|e| e.parse::<Format>().ok())
        })
        .unwrap_or(Format::K8s);
    let mut loaded: Vec<(String, Vec<u8>)> = Vec::with_capacity(inputs.len());
    for p in &inputs {
        let bytes = std::fs::read(p).map_err(|e| format!("reading {}: {e}", p.display()))?;
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("manifest.k8s")
            .to_owned();
        loaded.push((name, bytes));
    }
    let slices: Vec<(&str, &[u8])> = loaded
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let merged = merge_devops(&slices, target).map_err(|e| e.to_string())?;
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&output, &merged).map_err(|e| e.to_string())?;
    Ok(json!({
        "output": output.display().to_string(),
        "format": target,
        "input_count": inputs.len(),
        "output_bytes": merged.len(),
    }))
}

fn tool_fin_convert(args: &Value) -> Result<Value, String> {
    let input = PathBuf::from(require_str(args, "input")?);
    let output = PathBuf::from(require_str(args, "output")?);
    let target = args
        .get("format")
        .and_then(Value::as_str)
        .map(str::parse::<Format>)
        .transpose()
        .map_err(|e| e.to_string())?
        .or_else(|| {
            output
                .extension()
                .and_then(|e| e.to_str())
                .and_then(|e| e.parse::<Format>().ok())
        });
    let mut ops = Vec::new();
    if args.get("redact_pii").and_then(Value::as_bool).unwrap_or(false) {
        ops.push(Operation::FinRedactPii);
    }
    if args.get("reconcile").and_then(Value::as_bool).unwrap_or(false) {
        ops.push(Operation::FinReconcile);
    }
    if args.get("categorize").and_then(Value::as_bool).unwrap_or(false) {
        ops.push(Operation::FinCategorize);
    }
    if let Some(ccy) = args.get("currency").and_then(Value::as_str) {
        ops.push(Operation::FinConvertCurrency {
            target_currency: ccy.to_owned(),
            rate: args.get("rate").and_then(Value::as_f64).unwrap_or(1.0),
        });
    }
    let query = args.get("query").and_then(Value::as_str).map(str::to_owned);
    let min_amount = args.get("min_amount").and_then(Value::as_f64);
    let max_amount = args.get("max_amount").and_then(Value::as_f64);
    let direction = args.get("direction").and_then(Value::as_str).map(str::to_owned);
    if query.is_some() || min_amount.is_some() || max_amount.is_some() || direction.is_some() {
        ops.push(Operation::FinFilter {
            query,
            min_amount,
            max_amount,
            direction,
        });
    }
    if args.get("dedupe").and_then(Value::as_bool).unwrap_or(false) {
        ops.push(Operation::FinDedupe);
    }
    if let Some(by) = args.get("sort").and_then(Value::as_str) {
        ops.push(Operation::FinSort {
            by: by.to_owned(),
            descending: args.get("descending").and_then(Value::as_bool).unwrap_or(false),
        });
    }
    if args
        .get("trial_balance")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::FinTrialBalance);
    }
    if let Some(rate_pct) = args.get("split_tax").and_then(Value::as_f64) {
        ops.push(Operation::FinSplitTax {
            rate_pct,
            tax_account: args
                .get("tax_account")
                .and_then(Value::as_str)
                .unwrap_or("Expenses:Taxes")
                .to_owned(),
        });
    }
    let res = process_file_with_options_and_progress(
        &input,
        &output,
        &ops,
        target,
        None,
        ProcessOptions::default(),
        None,
    )
    .map_err(|e| e.to_string())?;
    Ok(json!({
        "input": input.display().to_string(),
        "output": output.display().to_string(),
        "source_format": res.source_format,
        "output_format": res.output_format,
        "input_bytes": res.before.byte_size,
        "output_bytes": res.after.byte_size,
        "applied_ops": res.applied_ops,
        "finance_after": res.after.finance,
    }))
}

fn tool_fin_merge(args: &Value) -> Result<Value, String> {
    let inputs = require_path_list(args, "inputs")?;
    let output = PathBuf::from(require_str(args, "output")?);
    let target = args
        .get("format")
        .and_then(Value::as_str)
        .map(str::parse::<Format>)
        .transpose()
        .map_err(|e| e.to_string())?
        .or_else(|| {
            output
                .extension()
                .and_then(|e| e.to_str())
                .and_then(|e| e.parse::<Format>().ok())
        })
        .unwrap_or(Format::Ofx);
    let mut loaded: Vec<(String, Vec<u8>)> = Vec::with_capacity(inputs.len());
    for p in &inputs {
        let bytes = std::fs::read(p).map_err(|e| format!("reading {}: {e}", p.display()))?;
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("statement.ofx")
            .to_owned();
        loaded.push((name, bytes));
    }
    let slices: Vec<(&str, &[u8])> = loaded
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let merged = merge_finance(&slices, target).map_err(|e| e.to_string())?;
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&output, &merged).map_err(|e| e.to_string())?;
    Ok(json!({
        "output": output.display().to_string(),
        "format": target,
        "input_count": inputs.len(),
        "output_bytes": merged.len(),
    }))
}

fn tool_acad_convert(args: &Value) -> Result<Value, String> {
    let input = PathBuf::from(require_str(args, "input")?);
    let output = PathBuf::from(require_str(args, "output")?);
    let target = args
        .get("format")
        .and_then(Value::as_str)
        .map(str::parse::<Format>)
        .transpose()
        .map_err(|e| e.to_string())?
        .or_else(|| {
            output
                .extension()
                .and_then(|e| e.to_str())
                .and_then(|e| e.parse::<Format>().ok())
        });

    let mut ops = Vec::new();
    if args.get("dedupe").and_then(Value::as_bool).unwrap_or(false) {
        ops.push(Operation::AcadDedupe);
    }
    if args.get("normalize").and_then(Value::as_bool).unwrap_or(false) {
        ops.push(Operation::AcadNormalize);
    }
    if args.get("strip_drafts").and_then(Value::as_bool).unwrap_or(false) {
        ops.push(Operation::AcadStripDrafts);
    }
    let min_year = args
        .get("min_year")
        .and_then(Value::as_i64)
        .and_then(|v| i32::try_from(v).ok());
    let max_year = args
        .get("max_year")
        .and_then(Value::as_i64)
        .and_then(|v| i32::try_from(v).ok());
    if min_year.is_some() || max_year.is_some() {
        ops.push(Operation::AcadFilterYear { min_year, max_year });
    }
    if let Some(et) = args.get("entry_type").and_then(Value::as_str) {
        ops.push(Operation::AcadFilterType {
            entry_type: et.to_owned(),
        });
    }
    if let Some(by) = args.get("sort").and_then(Value::as_str) {
        let descending = args
            .get("descending")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        ops.push(Operation::AcadSort {
            by: by.to_owned(),
            descending,
        });
    }
    if args
        .get("redact_authors")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::AcadRedactAuthors);
    }
    if args
        .get("compact_graph")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::AcadCompactGraph);
    }
    if let Some(style) = args.get("style").and_then(Value::as_str) {
        ops.push(Operation::AcadFormatStyle {
            style: style.to_owned(),
        });
    }
    if args
        .get("prune_broken_cites")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::AcadPruneBrokenCites);
    }

    let report = process_file_with_options_and_progress(
        &input,
        &output,
        &ops,
        target,
        None,
        ProcessOptions::default(),
        None,
    )
    .map_err(|e| e.to_string())?;
    Ok(json!({
        "input": input.display().to_string(),
        "output": output.display().to_string(),
        "source_format": report.source_format,
        "output_format": report.output_format,
        "input_bytes": report.before.byte_size,
        "output_bytes": report.after.byte_size,
        "applied_ops": report.applied_ops,
        "academic_after": report.after.academic,
    }))
}

fn tool_acad_merge(args: &Value) -> Result<Value, String> {
    let inputs = require_path_list(args, "inputs")?;
    let output = PathBuf::from(require_str(args, "output")?);
    let target = args
        .get("format")
        .and_then(Value::as_str)
        .map(str::parse::<Format>)
        .transpose()
        .map_err(|e| e.to_string())?
        .or_else(|| {
            output
                .extension()
                .and_then(|e| e.to_str())
                .and_then(|e| e.parse::<Format>().ok())
        })
        .unwrap_or(Format::Bibtex);
    let mut loaded: Vec<(String, Vec<u8>)> = Vec::with_capacity(inputs.len());
    for p in &inputs {
        let bytes = std::fs::read(p).map_err(|e| format!("reading {}: {e}", p.display()))?;
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("refs.bib")
            .to_owned();
        loaded.push((name, bytes));
    }
    let slices: Vec<(&str, &[u8])> = loaded
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let merged = merge_academic(&slices, target).map_err(|e| e.to_string())?;
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&output, &merged).map_err(|e| e.to_string())?;
    Ok(json!({
        "output": output.display().to_string(),
        "format": target,
        "input_count": inputs.len(),
        "output_bytes": merged.len(),
    }))
}

#[expect(clippy::too_many_lines, reason = "maps all 8 ML operations from MCP JSON arguments")]
fn tool_ml_convert(args: &Value) -> Result<Value, String> {
    let input = PathBuf::from(require_str(args, "input")?);
    let output = PathBuf::from(require_str(args, "output")?);
    let target = args
        .get("format")
        .and_then(Value::as_str)
        .map(str::parse::<Format>)
        .transpose()
        .map_err(|e| e.to_string())?
        .or_else(|| {
            output
                .extension()
                .and_then(|e| e.to_str())
                .and_then(|e| e.parse::<Format>().ok())
        });

    let mut ops = Vec::new();
    if args
        .get("redact_pii")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::MlRedactPii);
    }
    if args.get("dedupe").and_then(Value::as_bool).unwrap_or(false) {
        ops.push(Operation::MlDedupe);
    }
    if let Some(schema) = args.get("chat_schema").and_then(Value::as_str) {
        ops.push(Operation::MlConvertChatSchema {
            schema: schema.to_owned(),
        });
    }
    let role = args
        .get("role")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let min_tokens = args
        .get("min_tokens")
        .and_then(Value::as_u64)
        .and_then(|v| usize::try_from(v).ok());
    let max_tokens = args
        .get("max_tokens")
        .and_then(Value::as_u64)
        .and_then(|v| usize::try_from(v).ok());
    let query = args
        .get("query")
        .and_then(Value::as_str)
        .map(str::to_owned);
    if role.is_some() || min_tokens.is_some() || max_tokens.is_some() || query.is_some() {
        ops.push(Operation::MlFilterExamples {
            role,
            min_tokens,
            max_tokens,
            query,
        });
    }
    if args
        .get("strip_metadata")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::MlStripMetadata);
    }
    if let (Some(k), Some(v)) = (
        args.get("meta_key").and_then(Value::as_str),
        args.get("meta_value").and_then(Value::as_str),
    ) {
        ops.push(Operation::MlEditMetadata {
            key: k.to_owned(),
            value: v.to_owned(),
        });
    }
    if let Some(bits) = args
        .get("quantize_bits")
        .and_then(Value::as_u64)
        .and_then(|v| u8::try_from(v).ok())
    {
        ops.push(Operation::MlQuantizeEstimate { bits });
    }
    if let Some(by) = args.get("sort").and_then(Value::as_str) {
        let descending = args
            .get("descending")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        ops.push(Operation::MlSort {
            by: by.to_owned(),
            descending,
        });
    }
    if args
        .get("sanitize_nan")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::MlSanitizeNan);
    }
    if let Some(max_tokens) = args
        .get("truncate_tokens")
        .and_then(Value::as_u64)
        .and_then(|v| usize::try_from(v).ok())
    {
        ops.push(Operation::MlTruncateTokens { max_tokens });
    }

    let report = process_file_with_options_and_progress(
        &input,
        &output,
        &ops,
        target,
        None,
        ProcessOptions::default(),
        None,
    )
    .map_err(|e| e.to_string())?;
    Ok(json!({
        "input": input.display().to_string(),
        "output": output.display().to_string(),
        "source_format": report.source_format,
        "output_format": report.output_format,
        "input_bytes": report.before.byte_size,
        "output_bytes": report.after.byte_size,
        "applied_ops": report.applied_ops,
        "ml_after": report.after.ml,
    }))
}

fn tool_ml_merge(args: &Value) -> Result<Value, String> {
    let inputs = require_path_list(args, "inputs")?;
    let output = PathBuf::from(require_str(args, "output")?);
    let target = args
        .get("format")
        .and_then(Value::as_str)
        .map(str::parse::<Format>)
        .transpose()
        .map_err(|e| e.to_string())?
        .or_else(|| {
            output
                .extension()
                .and_then(|e| e.to_str())
                .and_then(|e| e.parse::<Format>().ok())
        })
        .unwrap_or(Format::ChatJsonl);
    let mut loaded: Vec<(String, Vec<u8>)> = Vec::with_capacity(inputs.len());
    for p in &inputs {
        let bytes = std::fs::read(p).map_err(|e| format!("reading {}: {e}", p.display()))?;
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("dataset.chatjsonl")
            .to_owned();
        loaded.push((name, bytes));
    }
    let slices: Vec<(&str, &[u8])> = loaded
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let merged = merge_ml(&slices, target).map_err(|e| e.to_string())?;
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&output, &merged).map_err(|e| e.to_string())?;
    Ok(json!({
        "output": output.display().to_string(),
        "format": target,
        "input_count": inputs.len(),
        "output_bytes": merged.len(),
    }))
}

#[expect(clippy::too_many_lines, reason = "maps all 8 healthcare/clinical MCP flags directly to Operations")]
fn tool_med_convert(args: &Value) -> Result<Value, String> {
    let input = PathBuf::from(require_str(args, "input")?);
    let output = PathBuf::from(require_str(args, "output")?);
    let target = args
        .get("format")
        .and_then(Value::as_str)
        .map(str::parse::<Format>)
        .transpose()
        .map_err(|e| e.to_string())?
        .or_else(|| {
            output
                .extension()
                .and_then(|e| e.to_str())
                .and_then(|e| e.parse::<Format>().ok())
        });

    let mut ops = Vec::new();
    if args
        .get("deidentify_hipaa")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::MedDeidentifyHipaa);
    }
    let code = args
        .get("code")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let abnormal_only = args
        .get("abnormal_only")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let min_value = args.get("min_value").and_then(Value::as_f64);
    let max_value = args.get("max_value").and_then(Value::as_f64);
    let query = args
        .get("query")
        .and_then(Value::as_str)
        .map(str::to_owned);
    if code.is_some() || abnormal_only || min_value.is_some() || max_value.is_some() || query.is_some() {
        ops.push(Operation::MedFilterObservations {
            code,
            abnormal_only,
            min_value,
            max_value,
            query,
        });
    }
    if let Some(ch_arr) = args.get("channels").and_then(Value::as_array) {
        let channels: Vec<String> = ch_arr
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect();
        if !channels.is_empty() {
            let drop = args
                .get("drop_channels")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            ops.push(Operation::MedFilterChannels { channels, drop });
        }
    }
    if args.get("start_secs").is_some() || args.get("end_secs").is_some() {
        ops.push(Operation::MedTrimSignal {
            start_secs: args.get("start_secs").and_then(Value::as_f64).unwrap_or(0.0),
            end_secs: args.get("end_secs").and_then(Value::as_f64),
        });
    }
    if args
        .get("normalize_units")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::MedNormalizeUnits);
    }
    if args.get("window_center").is_some() || args.get("window_width").is_some() {
        ops.push(Operation::MedWindowLevel {
            center: args
                .get("window_center")
                .and_then(Value::as_f64)
                .unwrap_or(128.0),
            width: args
                .get("window_width")
                .and_then(Value::as_f64)
                .unwrap_or(256.0),
        });
    }
    if args
        .get("strip_notes")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::MedStripNotes);
    }
    if let Some(by) = args.get("sort").and_then(Value::as_str) {
        let descending = args
            .get("descending")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        ops.push(Operation::MedSort {
            by: by.to_owned(),
            descending,
        });
    }
    if args
        .get("flag_abnormal")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::MedFlagAbnormal);
    }
    if let Some(target_hz) = args.get("resample_hz").and_then(Value::as_f64) {
        ops.push(Operation::MedResampleSignal { target_hz });
    }

    let report = process_file_with_options_and_progress(
        &input,
        &output,
        &ops,
        target,
        None,
        ProcessOptions::default(),
        None,
    )
    .map_err(|e| e.to_string())?;
    Ok(json!({
        "input": input.display().to_string(),
        "output": output.display().to_string(),
        "source_format": report.source_format,
        "output_format": report.output_format,
        "input_bytes": report.before.byte_size,
        "output_bytes": report.after.byte_size,
        "applied_ops": report.applied_ops,
        "med_after": report.after.med,
    }))
}

fn tool_med_merge(args: &Value) -> Result<Value, String> {
    let inputs = require_path_list(args, "inputs")?;
    let output = PathBuf::from(require_str(args, "output")?);
    let target = args
        .get("format")
        .and_then(Value::as_str)
        .map(str::parse::<Format>)
        .transpose()
        .map_err(|e| e.to_string())?
        .or_else(|| {
            output
                .extension()
                .and_then(|e| e.to_str())
                .and_then(|e| e.parse::<Format>().ok())
        })
        .unwrap_or(Format::FhirJson);
    let mut loaded: Vec<(String, Vec<u8>)> = Vec::with_capacity(inputs.len());
    for p in &inputs {
        let bytes = std::fs::read(p).map_err(|e| format!("reading {}: {e}", p.display()))?;
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("record.fhir.json")
            .to_owned();
        loaded.push((name, bytes));
    }
    let slices: Vec<(&str, &[u8])> = loaded
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let merged = merge_med(&slices, target).map_err(|e| e.to_string())?;
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&output, &merged).map_err(|e| e.to_string())?;
    Ok(json!({
        "output": output.display().to_string(),
        "format": target,
        "input_count": inputs.len(),
        "output_bytes": merged.len(),
    }))
}

fn tool_game_convert(args: &Value) -> Result<Value, String> {
    let input = PathBuf::from(require_str(args, "input")?);
    let output = PathBuf::from(require_str(args, "output")?);
    let target = args
        .get("format")
        .and_then(Value::as_str)
        .map(str::parse::<Format>)
        .transpose()
        .map_err(|e| e.to_string())?
        .or_else(|| {
            output
                .extension()
                .and_then(|e| e.to_str())
                .and_then(|e| e.parse::<Format>().ok())
        });

    let mut ops = Vec::new();
    if args
        .get("strip_hidden_layers")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::GameStripHiddenLayers);
    }
    if let Some(factor) = args.get("scale_voxels").and_then(Value::as_f64) {
        ops.push(Operation::GameScaleVoxels { factor });
    }
    let start_frame = args.get("start_frame").and_then(Value::as_u64).map(|n| n as usize);
    let end_frame = args.get("end_frame").and_then(Value::as_u64).map(|n| n as usize);
    if start_frame.is_some() || end_frame.is_some() {
        ops.push(Operation::GameTrimMocap {
            start_frame: start_frame.unwrap_or(0),
            end_frame,
        });
    }
    if let Some(target_fps) = args.get("resample_fps").and_then(Value::as_f64) {
        ops.push(Operation::GameResampleMocap { target_fps });
    }
    if args
        .get("prune_unused")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::GamePruneUnused);
    }
    if let Some(max_colors) = args.get("quantize_palette").and_then(Value::as_u64) {
        ops.push(Operation::GameQuantizePalette {
            max_colors: max_colors as usize,
        });
    }
    let query = args.get("query").and_then(Value::as_str).map(ToOwned::to_owned);
    let min_size = args.get("min_size").and_then(Value::as_u64).map(|n| n as u32);
    if query.is_some() || min_size.is_some() {
        ops.push(Operation::GameFilterRegions { query, min_size });
    }
    if args
        .get("normalize_pbr")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::GameNormalizePbr);
    }
    if args
        .get("strip_comments")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        ops.push(Operation::GameStripComments);
    }
    if let Some(by) = args.get("sort").and_then(Value::as_str) {
        let descending = args
            .get("descending")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        ops.push(Operation::GameSort {
            by: by.to_owned(),
            descending,
        });
    }

    let report = process_file_with_options_and_progress(
        &input,
        &output,
        &ops,
        target,
        None,
        ProcessOptions::default(),
        None,
    )
    .map_err(|e| e.to_string())?;
    Ok(json!({
        "input": input.display().to_string(),
        "output": output.display().to_string(),
        "source_format": report.source_format,
        "output_format": report.output_format,
        "input_bytes": report.before.byte_size,
        "output_bytes": report.after.byte_size,
        "applied_ops": report.applied_ops,
        "game_after": report.after.game,
    }))
}

fn tool_game_merge(args: &Value) -> Result<Value, String> {
    let inputs = require_path_list(args, "inputs")?;
    let output = PathBuf::from(require_str(args, "output")?);
    let target = args
        .get("format")
        .and_then(Value::as_str)
        .map(str::parse::<Format>)
        .transpose()
        .map_err(|e| e.to_string())?
        .or_else(|| {
            output
                .extension()
                .and_then(|e| e.to_str())
                .and_then(|e| e.parse::<Format>().ok())
        })
        .unwrap_or(Format::Atlas);
    let mut loaded: Vec<(String, Vec<u8>)> = Vec::with_capacity(inputs.len());
    for p in &inputs {
        let bytes = std::fs::read(p).map_err(|e| format!("reading {}: {e}", p.display()))?;
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("asset.atlas")
            .to_owned();
        loaded.push((name, bytes));
    }
    let slices: Vec<(&str, &[u8])> = loaded
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let merged = merge_game(&slices, target).map_err(|e| e.to_string())?;
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&output, &merged).map_err(|e| e.to_string())?;
    Ok(json!({
        "output": output.display().to_string(),
        "format": target,
        "input_count": inputs.len(),
        "output_bytes": merged.len(),
    }))
}

fn tool_telemetry_convert(args: &Value) -> Result<Value, String> {
    let input = PathBuf::from(require_str(args, "input")?);
    let output = PathBuf::from(require_str(args, "output")?);
    let target = args
        .get("format")
        .and_then(Value::as_str)
        .map(str::parse::<Format>)
        .transpose()
        .map_err(|e| e.to_string())?
        .or_else(|| {
            output
                .extension()
                .and_then(|e| e.to_str())
                .and_then(|e| e.parse::<Format>().ok())
        });

    let mut ops = Vec::new();
    let can_ids: Vec<String> = args
        .get("can_ids")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|v| v.as_str().map(ToOwned::to_owned)).collect())
        .unwrap_or_default();
    let topics: Vec<String> = args
        .get("topics")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|v| v.as_str().map(ToOwned::to_owned)).collect())
        .unwrap_or_default();
    let query = args.get("query").and_then(Value::as_str).map(ToOwned::to_owned);
    if !can_ids.is_empty() || !topics.is_empty() || query.is_some() {
        ops.push(Operation::TelemFilterIds { can_ids, topics, query });
    }
    if let Some(target_hz) = args.get("resample_hz").and_then(Value::as_f64) {
        ops.push(Operation::TelemResample { target_hz });
    }
    if let Some(start_sec) = args.get("rebase_time").and_then(Value::as_f64) {
        ops.push(Operation::TelemRebaseTime { start_sec });
    }
    if let Some(dp) = args.get("anonymize_gps").and_then(Value::as_u64) {
        ops.push(Operation::TelemAnonymizeGps {
            precision_decimals: dp.min(6) as u8,
            shift_lat: args.get("shift_lat").and_then(Value::as_f64).unwrap_or(0.0),
            shift_lon: args.get("shift_lon").and_then(Value::as_f64).unwrap_or(0.0),
        });
    }
    let max_altitude_m = args.get("max_altitude_m").and_then(Value::as_f64);
    let max_speed_mps = args.get("max_speed_mps").and_then(Value::as_f64);
    let max_effort = args.get("max_effort").and_then(Value::as_f64);
    if max_altitude_m.is_some() || max_speed_mps.is_some() || max_effort.is_some() {
        ops.push(Operation::TelemClampLimits {
            max_altitude_m,
            max_speed_mps,
            max_effort,
        });
    }
    if args.get("strip_errors").and_then(Value::as_bool).unwrap_or(false) {
        ops.push(Operation::TelemStripErrors);
    }
    if args.get("normalize_units").and_then(Value::as_bool).unwrap_or(false) {
        ops.push(Operation::TelemNormalizeUnits);
    }
    if args.get("audit_robot").and_then(Value::as_bool).unwrap_or(false) {
        ops.push(Operation::TelemAuditRobot);
    }
    if args.get("strip_metadata").and_then(Value::as_bool).unwrap_or(false) {
        ops.push(Operation::TelemStripMetadata);
    }
    if let Some(by) = args.get("sort").and_then(Value::as_str) {
        let descending = args.get("descending").and_then(Value::as_bool).unwrap_or(false);
        ops.push(Operation::TelemSort {
            by: by.to_owned(),
            descending,
        });
    }

    let report = process_file_with_options_and_progress(
        &input,
        &output,
        &ops,
        target,
        None,
        ProcessOptions::default(),
        None,
    )
    .map_err(|e| e.to_string())?;
    Ok(json!({
        "input": input.display().to_string(),
        "output": output.display().to_string(),
        "source_format": report.source_format,
        "output_format": report.output_format,
        "input_bytes": report.before.byte_size,
        "output_bytes": report.after.byte_size,
        "applied_ops": report.applied_ops,
        "telemetry_after": report.after.telemetry,
    }))
}

fn tool_telemetry_merge(args: &Value) -> Result<Value, String> {
    let inputs = require_path_list(args, "inputs")?;
    let output = PathBuf::from(require_str(args, "output")?);
    let target = args
        .get("format")
        .and_then(Value::as_str)
        .map(str::parse::<Format>)
        .transpose()
        .map_err(|e| e.to_string())?
        .or_else(|| {
            output
                .extension()
                .and_then(|e| e.to_str())
                .and_then(|e| e.parse::<Format>().ok())
        })
        .unwrap_or(Format::Candump);
    let mut loaded: Vec<(String, Vec<u8>)> = Vec::with_capacity(inputs.len());
    for p in &inputs {
        let bytes = std::fs::read(p).map_err(|e| format!("reading {}: {e}", p.display()))?;
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("trace.candump")
            .to_owned();
        loaded.push((name, bytes));
    }
    let slices: Vec<(&str, &[u8])> = loaded
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let merged = merge_telemetry(&slices, target).map_err(|e| e.to_string())?;
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&output, &merged).map_err(|e| e.to_string())?;
    Ok(json!({
        "output": output.display().to_string(),
        "format": target,
        "input_count": inputs.len(),
        "output_bytes": merged.len(),
    }))
}

#[expect(clippy::too_many_lines, reason = "lists all 280 formats and 241 operations in one JSON object")]
fn tool_list_formats() -> Value {
    const OPERATIONS: &[&str] = &[
        "strip-layers",
            "flatten",
            "recolor",
            "recolor-map",
            "resize",
            "pad",
            "trim",
            "remove-bg",
            "composite",
            "grayscale",
            "invert",
            "adjust-color",
            "duotone",
            "aspect-frame",
            "stamp",
            "qr-stamp",
            "lut-3d",
            "tonemap",
            "normal-map",
            "channel-pack",
            "tile-seamless",
            "dither",
            "pixelate",
            "halftone",
            "target-size",
            "strip-animations",
            "strip-metadata",
            "scale-3d",
            "center-3d",
            "decimate-3d",
            "audio-normalize",
            "audio-trim",
            "audio-fade",
            "audio-gain",
            "audio-reverse",
            "audio-mono",
            "audio-speed",
            "video-preset",
            "video-codec",
            "video-trim",
            "video-fps",
            "video-speed",
            "video-mute",
            "video-faststart",
            "video-deinterlace",
            "video-autocrop",
            "video-extract-frame",
            "video-contact-sheet",
            "video-burn-subtitles",
            "video-tracks",
            "video-mux-subtitle",
            "video-hdr-to-sdr",
            "video-encode-opts",
            "video-rotate",
            "video-crop",
            "video-fade",
            "video-cleanup",
            "video-reverse",
            "video-replace-audio",
            "video-overlay",
            "video-loudnorm",
            "video-trim-silence",
            "sub-shift",
            "sub-speed",
            "sub-clean",
            "sub-wrap",
            "sub-style",
            "raw-develop",
            "auto-orient",
            "strip-gps",
            "print-prep",
            "copyright-tag",
            "doc-page-range",
            "doc-watermark",
            "doc-compress-images",
            "doc-strip-metadata",
            "data-select-columns",
            "data-filter",
            "data-sort",
            "data-dedupe",
            "data-limit",
            "data-mask-pii",
            "loc-sort-keys",
            "loc-dedupe-keys",
            "loc-filter",
            "loc-fill-missing",
            "loc-normalize-placeholders",
            "loc-redact-secrets",
            "geo-simplify",
            "geo-round-precision",
            "geo-clip-bbox",
            "geo-rewind",
            "geo-filter",
            "geo-strip-properties",
            "bio-reverse-complement",
            "bio-transcribe",
            "bio-translate",
            "bio-trim-quality",
            "bio-filter-length",
            "bio-filter-quality",
            "bio-strip-hetatm",
            "bio-center-molecule",
            "bio-strip-metadata",
            "bio-find-orfs",
            "cad-scale",
            "cad-normalize-origin",
            "cad-filter-layer",
            "cad-flatten-layers",
            "cad-optimize-toolpath",
            "cad-simplify",
            "cad-offset",
            "cad-panelize",
            "cad-extrude",
            "cad-mirror",
            "cad-rotate",
            "music-transpose",
            "music-tempo",
            "music-quantize",
            "music-velocity-normalize",
            "music-filter-tracks",
            "music-trim",
            "music-humanize",
            "music-merge",
            "music-swing",
            "music-arpeggiate",
            "archive-filter",
            "archive-strip-prefix",
            "archive-add-prefix",
            "archive-dedupe",
            "archive-normalize",
            "archive-recompress",
            "archive-flatten",
            "archive-manifest",
            "archive-rename",
            "archive-chmod",
            "web-redact-pii",
            "web-strip-headers",
            "web-strip-attachments",
            "web-filter",
            "web-dedupe",
            "web-sort",
            "web-strip-html",
            "web-limit",
            "web-canonicalize-urls",
            "web-extract-links",
            "log-filter",
            "log-redact-pii",
            "log-dedupe",
            "log-sort",
            "log-time-shift",
            "log-extract-fields",
            "log-sample",
            "log-limit",
            "log-anonymize-ip",
            "log-correlate-trace",
            "log-cluster-patterns",
            "sec-strip-private-keys",
            "sec-filter-expired",
            "sec-redact-claims",
            "sec-dedupe",
            "sec-sort",
            "sec-normalize",
            "sec-order-chain",
            "sec-filter-license",
            "net-filter",
            "net-anonymize-ip",
            "net-dedupe",
            "net-sort",
            "net-strip-payload",
            "net-limit",
            "net-filter-bpf",
            "net-extract-dns",
            "devops-pin-versions",
            "devops-redact-secrets",
            "devops-harden",
            "devops-filter",
            "devops-dedupe",
            "devops-sort",
            "devops-extract-images",
            "devops-validate-refs",
            "fin-redact-pii",
            "fin-reconcile",
            "fin-categorize",
            "fin-convert-currency",
            "fin-filter",
            "fin-dedupe",
            "fin-sort",
            "fin-trial-balance",
            "fin-split-tax",
            "acad-dedupe",
            "acad-normalize",
            "acad-strip-drafts",
            "acad-filter-year",
            "acad-filter-type",
            "acad-sort",
            "acad-redact-authors",
            "acad-compact-graph",
            "acad-format-style",
            "acad-prune-broken-cites",
            "ml-redact-pii",
            "ml-dedupe",
            "ml-convert-chat-schema",
            "ml-filter-examples",
            "ml-strip-metadata",
            "ml-edit-metadata",
            "ml-quantize-estimate",
            "ml-sort",
            "ml-sanitize-nan",
            "ml-truncate-tokens",
            "med-deidentify-hipaa",
            "med-filter-observations",
            "med-filter-channels",
            "med-trim-signal",
            "med-normalize-units",
            "med-window-level",
            "med-strip-notes",
            "med-sort",
            "med-flag-abnormal",
            "med-resample-signal",
            "game-strip-hidden-layers",
            "game-scale-voxels",
            "game-trim-mocap",
            "game-resample-mocap",
            "game-prune-unused",
            "game-quantize-palette",
            "game-filter-regions",
            "game-normalize-pbr",
            "game-strip-comments",
            "game-sort",
            "telem-filter-ids",
            "telem-resample",
            "telem-rebase-time",
            "telem-anonymize-gps",
            "telem-clamp-limits",
            "telem-strip-errors",
            "telem-normalize-units",
            "telem-audit-robot",
            "telem-strip-metadata",
            "telem-sort",
            "optimize",
            "exec",
    ];
    let formats: Vec<Value> = Format::all()
        .iter()
        .map(|f| {
            json!({
                "format": f,
                "extension": f.extension(),
                "kind": f.kind(),
                "mime": f.mime_type(),
                "export_targets": f.export_targets(),
            })
        })
        .collect();
    json!({
        "count": formats.len(),
        "formats": formats,
        "operations": OPERATIONS,
    })
}

fn parse_ops(raw: Option<&Value>) -> Result<Vec<Operation>, String> {
    match raw {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(val) => serde_json::from_value::<Vec<Operation>>(val.clone())
            .map_err(|e| format!("invalid ops array: {e}")),
    }
}

fn require_str<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    args.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| format!("missing required string parameter `{key}`"))
}

fn json_rpc_ok(id: &Value, result: &Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result
    })
}

fn json_rpc_error(id: &Value, code: i32, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message
        }
    })
}

#[expect(
    clippy::too_many_lines,
    reason = "JSON schema catalog lists all 9 MCP tools in one declarative array"
)]
fn tool_definitions() -> Value {
    let ops_schema = json!({
        "type": "array",
        "description": "Ordered list of Export² operations (e.g. {\"op\":\"strip-layers\",\"target\":{\"mode\":\"hidden\"}}, {\"op\":\"recolor\",\"from\":\"#ff0000\",\"to\":\"#1d4ed8\",\"tolerance\":0.25}, {\"op\":\"resize\",\"width\":512,\"mode\":\"fit\"}, {\"op\":\"trim\"}, {\"op\":\"scale-3d\",\"factor\":0.5}, {\"op\":\"optimize\"}).",
        "items": { "type": "object" }
    });

    json!([
        {
            "name": "inspect_file",
            "description": "Inspect a 2D raster (PNG/JPG/WebP/GIF/ICO), PSD, SVG, Lottie JSON, or 3D (GLB/glTF/OBJ/STL) file to read its dimensions, layers, colors, animations, 3D materials/nodes, and supported export targets.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Absolute or relative path to the asset file." }
                },
                "required": ["path"]
            }
        },
        {
            "name": "convert_file",
            "description": "Convert and transform a single creative asset through an ordered pipeline of operations and write the output file.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": { "type": "string", "description": "Path to source asset file." },
                    "output": { "type": "string", "description": "Path to destination file." },
                    "format": { "type": "string", "description": "Optional explicit target format (png, webp, jpeg, gif, ico, svg, lottie, glb, gltf, obj, stl)." },
                    "quality": { "type": "integer", "minimum": 1, "maximum": 100, "description": "Optional JPEG/WebP quality." },
                    "ops": ops_schema
                },
                "required": ["input", "output"]
            }
        },
        {
            "name": "batch_convert",
            "description": "Convert and transform all matching assets in a directory in parallel using Rayon.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": { "type": "string", "description": "Input file or directory path." },
                    "output_dir": { "type": "string", "description": "Destination directory for exported assets." },
                    "format": { "type": "string", "description": "Optional target format." },
                    "glob": { "type": "string", "description": "Optional filename glob filter (e.g. '*.svg')." },
                    "quality": { "type": "integer", "minimum": 1, "maximum": 100 },
                    "dry_run": { "type": "boolean", "description": "If true, plans outputs without writing files." },
                    "ops": ops_schema
                },
                "required": ["input", "output_dir"]
            }
        },
        {
            "name": "run_recipe",
            "description": "Execute a deterministic Export² YAML/JSON recipe across a file or directory in parallel.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "recipe_path": { "type": "string", "description": "Path to a .yaml/.json recipe file." },
                    "recipe_yaml": { "type": "string", "description": "Inline YAML recipe string (alternative to recipe_path)." },
                    "input": { "type": "string", "description": "Input file or directory." },
                    "output_dir": { "type": "string", "description": "Destination directory." },
                    "dry_run": { "type": "boolean" }
                },
                "required": ["input", "output_dir"]
            }
        },
        {
            "name": "check_assets",
            "description": "Lint creative assets against size, dimension, hidden-layer, animation, or 3D triangle budgets, with optional in-place auto-fix.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": { "type": "string", "description": "File or directory path to lint." },
                    "max_bytes": { "type": "integer" },
                    "max_width": { "type": "integer" },
                    "max_height": { "type": "integer" },
                    "forbid_hidden_layers": { "type": "boolean" },
                    "forbid_animations": { "type": "boolean" },
                    "max_triangles": { "type": "integer" },
                    "max_cad_entities": { "type": "integer" },
                    "max_cad_width_mm": { "type": "number" },
                    "min_cad_feature_mm": { "type": "number" },
                    "forbid_ml_pii": { "type": "boolean" },
                    "forbid_ml_nan": { "type": "boolean" },
                    "forbid_ml_pickle": { "type": "boolean" },
                    "max_ml_vram_mb": { "type": "number" },
                    "forbid_hipaa_phi": { "type": "boolean" },
                    "forbid_med_abnormal": { "type": "boolean" },
                    "forbid_dicom_private_tags": { "type": "boolean" },
                    "forbid_game_hidden_layers": { "type": "boolean" },
                    "forbid_game_missing_refs": { "type": "boolean" },
                    "max_game_frames": { "type": "integer" },
                    "forbid_telem_errors": { "type": "boolean" },
                    "forbid_telem_gps_pii": { "type": "boolean" },
                    "forbid_robot_invalid_joints": { "type": "boolean" },
                    "fix": { "type": "boolean", "description": "Automatically repair fixable violations in place." }
                },
                "required": ["input"]
            }
        },
        {
            "name": "diff_assets",
            "description": "Compute perceptual pixel diff (changed %, RMSE, optional heatmap PNG) and structural diff (layers, colors, 3D triangles) between two creative assets.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "before": { "type": "string", "description": "Original asset path." },
                    "after": { "type": "string", "description": "Modified asset path." },
                    "heatmap": { "type": "string", "description": "Optional output path for diff heatmap PNG." }
                },
                "required": ["before", "after"]
            }
        },
        {
            "name": "pack_atlas",
            "description": "Pack multiple creative assets (PNG, SVG, PSD, Lottie, GLB) into a single texture atlas PNG/WebP and JSON sprite manifest.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "inputs": { "type": "array", "items": { "type": "string" } },
                    "output": { "type": "string" },
                    "manifest": { "type": "string" },
                    "padding": { "type": "integer" },
                    "max_width": { "type": "integer" }
                },
                "required": ["inputs", "output"]
            }
        },
        {
            "name": "contact_sheet",
            "description": "Render multiple mixed creative assets (2D, SVG, PSD, Lottie, 3D GLB) into a labeled studio contact sheet grid image.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "inputs": { "type": "array", "items": { "type": "string" } },
                    "output": { "type": "string" },
                    "columns": { "type": "integer" },
                    "cell_size": { "type": "integer" },
                    "gap": { "type": "integer" },
                    "background": { "type": "string" }
                },
                "required": ["inputs", "output"]
            }
        },
        {
            "name": "list_formats",
            "description": "List all supported media formats, valid export target matrices, and available operations.",
            "inputSchema": {
                "type": "object",
                "properties": {}
            }
        },
        {
            "name": "video_accel_probe",
            "description": "Probe host hardware video encoders (VideoToolbox, NVENC, QSV, VAAPI, software) and FFmpeg availability.",
            "inputSchema": {
                "type": "object",
                "properties": {}
            }
        },
        {
            "name": "video_concat",
            "description": "Join multiple video clips losslessly (-c copy) or with chained xfade transitions (fade, wipeleft, dissolve).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "inputs": { "type": "array", "items": { "type": "string" } },
                    "output": { "type": "string" },
                    "transition": { "type": "string" },
                    "duration": { "type": "number" }
                },
                "required": ["inputs", "output"]
            }
        },
        {
            "name": "video_hls",
            "description": "Package an adaptive multi-rendition HLS ladder (.m3u8 + .ts) or modern CMAF fMP4 (DASH manifest.mpd + HLS master.m3u8).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": { "type": "string" },
                    "output_dir": { "type": "string" },
                    "segment_secs": { "type": "integer" },
                    "cmaf": { "type": "boolean" }
                },
                "required": ["input", "output_dir"]
            }
        },
        {
            "name": "video_split",
            "description": "Losslessly split a video at keyframe boundaries into N-second chunks.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": { "type": "string" },
                    "output_dir": { "type": "string" },
                    "segment_secs": { "type": "integer" }
                },
                "required": ["input", "output_dir"]
            }
        },
        {
            "name": "video_diff",
            "description": "Compute objective perceptual video quality metrics (PSNR, SSIM, and VMAF when supported) between reference and transcoded clips.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "reference": { "type": "string" },
                    "distorted": { "type": "string" }
                },
                "required": ["reference", "distorted"]
            }
        },
        {
            "name": "video_scenes",
            "description": "Detect scene changes, extract keyframe stills, and generate a sharp non-black hero thumbnail.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": { "type": "string" },
                    "output_dir": { "type": "string" },
                    "threshold": { "type": "number" },
                    "max_frames": { "type": "integer" }
                },
                "required": ["input", "output_dir"]
            }
        },
        {
            "name": "video_sprites_vtt",
            "description": "Generate player-ready hover-scrub JPEG sprite sheet (sprites.jpg) and WebVTT cues (thumbs.vtt).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": { "type": "string" },
                    "output_dir": { "type": "string" },
                    "interval_secs": { "type": "number" },
                    "columns": { "type": "integer" },
                    "thumb_width": { "type": "integer" }
                },
                "required": ["input", "output_dir"]
            }
        },
        {
            "name": "video_chunked_transcode",
            "description": "Split a long video at keyframes, transcode chunks concurrently across bounded worker threads, and lossless-concat back.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": { "type": "string" },
                    "output": { "type": "string" },
                    "chunk_secs": { "type": "integer" },
                    "jobs": { "type": "integer" },
                    "quality": { "type": "integer" },
                    "ops": ops_schema
                },
                "required": ["input", "output"]
            }
        },
        {
            "name": "photo_metadata",
            "description": "Inspect camera EXIF (Make, Model, ISO, aperture, shutter, focal length, orientation), GPS coordinates, ICC color profile, and XMP copyright/artist metadata across JPEG, PNG, WebP, TIFF, HEIC, AVIF, JXL, and Camera RAW (DNG, CR2, NEF, ARW).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Path to photo or Camera RAW file." }
                },
                "required": ["path"]
            }
        },
        {
            "name": "doc_merge",
            "description": "Merge two or more documents (PDF, DOCX, PPTX, EPUB, Markdown, RTF) into a single multi-page PDF file in pure Rust.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "inputs": { "type": "array", "items": { "type": "string" }, "description": "Ordered input document paths." },
                    "output": { "type": "string", "description": "Output merged PDF path." }
                },
                "required": ["inputs", "output"]
            }
        },
        {
            "name": "data_convert",
            "description": "Query, filter, sort, deduplicate, mask PII, and cross-convert spreadsheets & structured data (CSV, TSV, XLSX, JSON, JSONL, YAML, TOML, XML, SQL, Markdown, HTML, PDF, PNG).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": { "type": "string", "description": "Path to input data or spreadsheet file." },
                    "output": { "type": "string", "description": "Destination output file path." },
                    "format": { "type": "string", "description": "Optional explicit target format (csv, tsv, xlsx, jsondata, jsonl, yaml, toml, xmldata, sql, markdown, html, pdf, png)." },
                    "select": { "type": "array", "items": { "type": "string" }, "description": "Optional ordered list of column names to keep." },
                    "filter_column": { "type": "string", "description": "Optional column to filter on." },
                    "filter_op": { "type": "string", "description": "Filter operator (eq, neq, contains, starts_with, gt, gte, lt, lte, non_empty)." },
                    "filter_value": { "type": "string", "description": "Value to compare against." },
                    "sort": { "type": "string", "description": "Optional column to sort by." },
                    "desc": { "type": "boolean", "description": "Sort descending when true." },
                    "dedupe": { "type": "boolean", "description": "Remove duplicate rows." },
                    "limit": { "type": "integer", "description": "Maximum number of rows to keep." },
                    "offset": { "type": "integer", "description": "Starting row offset." },
                    "mask_pii": { "type": "boolean", "description": "Auto-detect and redact PII (emails, phones, SSNs, IPs, secrets)." }
                },
                "required": ["input", "output"]
            }
        },
        {
            "name": "data_merge",
            "description": "Merge multiple spreadsheets or structured datasets (CSV, TSV, XLSX, JSON, JSONL, YAML, TOML, XML, SQL) into one multi-sheet Excel .xlsx workbook in pure Rust.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "inputs": { "type": "array", "items": { "type": "string" }, "description": "Ordered input dataset paths." },
                    "output": { "type": "string", "description": "Output multi-sheet .xlsx path." }
                },
                "required": ["inputs", "output"]
            }
        },
        {
            "name": "loc_convert",
            "description": "Audit, transform (sort, dedupe, filter, fill missing, normalize placeholders, redact secrets), and cross-convert localization catalogs, app configs, calendars, and contacts (xcstrings, strings, android-xml, arb, po, xliff, properties, ini, env, ics, vcf, csv, xlsx).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": { "type": "string", "description": "Path to input catalog, config, calendar, contacts, or spreadsheet file." },
                    "output": { "type": "string", "description": "Destination output path." },
                    "format": { "type": "string", "description": "Optional explicit target format." },
                    "sort": { "type": "boolean" },
                    "desc": { "type": "boolean" },
                    "dedupe": { "type": "boolean" },
                    "locale": { "type": "string" },
                    "missing_only": { "type": "boolean" },
                    "prefix": { "type": "string" },
                    "fill_missing": { "type": "boolean" },
                    "fallback": { "type": "string" },
                    "placeholders": { "type": "string", "description": "Target placeholder syntax: printf, apple, icu, or mustache." },
                    "redact_secrets": { "type": "boolean" }
                },
                "required": ["input", "output"]
            }
        },
        {
            "name": "loc_merge",
            "description": "Merge multiple localization or config files (e.g. en.arb, fr.arb, de.po, en.strings) into one unified .xcstrings, .xliff, .xlsx, or .csv catalog in pure Rust.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "inputs": { "type": "array", "items": { "type": "string" }, "description": "Ordered input catalog/config paths." },
                    "output": { "type": "string", "description": "Destination unified catalog path." },
                    "format": { "type": "string", "description": "Optional target format (default inferred from output or xcstrings)." }
                },
                "required": ["inputs", "output"]
            }
        },
        {
            "name": "geo_convert",
            "description": "Inspect, simplify, round coordinates, clip to bbox, rewind RFC 7946 winding, filter, strip properties, render SVG/PNG maps, and cross-convert geospatial/GPS formats (geojson, geojsonl, kml, kmz, gpx, topojson, wkt, polyline, shp, csv, xlsx).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": { "type": "string", "description": "Path to input geospatial or lat/lon tabular file." },
                    "output": { "type": "string", "description": "Destination output path." },
                    "format": { "type": "string", "description": "Optional explicit target format." },
                    "simplify_m": { "type": "number", "description": "Ramer-Douglas-Peucker simplification tolerance in meters." },
                    "decimals": { "type": "integer", "description": "Coordinate decimal rounding precision (0..=10)." },
                    "clip_bbox": { "type": "array", "items": { "type": "number" }, "description": "[min_lon, min_lat, max_lon, max_lat]." },
                    "rewind": { "type": "boolean" },
                    "geometry_type": { "type": "string" },
                    "property_key": { "type": "string" },
                    "property_value": { "type": "string" },
                    "keep_properties": { "type": "array", "items": { "type": "string" } },
                    "strip_metadata": { "type": "boolean" }
                },
                "required": ["input", "output"]
            }
        },
        {
            "name": "geo_merge",
            "description": "Merge multiple geospatial layers (geojson, gpx, kml, kmz, topojson, wkt, polyline, shp, csv) into one unified GeoJSON, KML, KMZ, GPX, TopoJSON, WKT, or SVG map in pure Rust.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "inputs": { "type": "array", "items": { "type": "string" }, "description": "Ordered input geospatial paths." },
                    "output": { "type": "string", "description": "Destination merged file path." },
                    "format": { "type": "string", "description": "Optional target format (default inferred from output or geojson)." }
                },
                "required": ["inputs", "output"]
            }
        },
        {
            "name": "bio_convert",
            "description": "Inspect, transform (reverse-complement, transcribe, translate, Phred quality trim, length/quality filter, strip HETATM/water, center 3D molecule), render scientific SVG/PNG figures or 3D OBJ/STL meshes, and cross-convert bioinformatics & molecular formats (fasta, fastq, genbank, gff3, bed, biovcf, pdb, mmcif, sdf).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": { "type": "string", "description": "Path to input bio or molecular file." },
                    "output": { "type": "string", "description": "Destination output path." },
                    "format": { "type": "string", "description": "Optional explicit target format." },
                    "revcomp": { "type": "boolean" },
                    "to_rna": { "type": "boolean" },
                    "translate_frame": { "type": "integer", "description": "Reading frame 1, 2, or 3." },
                    "trim_phred": { "type": "integer", "description": "Minimum Phred+33 quality threshold for end trimming." },
                    "min_len": { "type": "integer" },
                    "max_len": { "type": "integer" },
                    "min_qual": { "type": "number" },
                    "strip_hetatm": { "type": "boolean" },
                    "center": { "type": "boolean" },
                    "strip_metadata": { "type": "boolean" },
                    "find_orfs": { "type": "integer", "description": "Scan all 6 reading frames and extract protein ORFs >= min_aa." }
                },
                "required": ["input", "output"]
            }
        },
        {
            "name": "bio_merge",
            "description": "Merge multiple scientific/bio files (fasta, fastq, genbank, gff3, bed, biovcf, pdb, mmcif, sdf) into one unified FASTA, GFF3, BED, BioVCF, PDB, mmCIF, SDF, or SVG in pure Rust.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "inputs": { "type": "array", "items": { "type": "string" }, "description": "Ordered input bio or molecular paths." },
                    "output": { "type": "string", "description": "Destination merged file path." },
                    "format": { "type": "string", "description": "Optional target format (default inferred from output or fasta)." }
                },
                "required": ["inputs", "output"]
            }
        },
        {
            "name": "cad_convert",
            "description": "Inspect, transform (scale, normalize origin, filter/flatten layers, TSP toolpath optimization, RDP simplify, kerf offset, PCB panelize, 3D extrude), render technical SVG/PNG blueprints or 3D OBJ/STL/GLB meshes, and cross-convert 2D CAD, PCB & CAM formats (dxf, gcode, hpgl, gerber, excellon, kicad-pcb, step, iges, dst).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": { "type": "string", "description": "Path to input CAD, PCB, or CAM file." },
                    "output": { "type": "string", "description": "Destination output path." },
                    "format": { "type": "string", "description": "Optional explicit target format." },
                    "scale": { "type": "number", "description": "Uniform scale factor (e.g. 25.4 for in->mm)." },
                    "normalize_origin": { "type": "boolean", "description": "Snap lower-left bounding box to (0,0)." },
                    "normalize_origin_mm": { "type": "number", "description": "Snap lower-left bounding box to (margin, margin) mm." },
                    "filter_layer": { "type": "string", "description": "Keep only layers matching this glob/substring." },
                    "strip_layer": { "type": "string", "description": "Remove layers matching this glob/substring." },
                    "flatten_layers": { "type": "string", "description": "Flatten all layers into one destination layer name." },
                    "optimize_toolpath": { "type": "boolean", "description": "Greedy nearest-neighbor TSP reordering to minimize rapid travel." },
                    "simplify_mm": { "type": "number", "description": "Ramer-Douglas-Peucker polyline tolerance in mm." },
                    "offset_mm": { "type": "number", "description": "Kerf / cutter radius compensation offset in mm." },
                    "panel_cols": { "type": "integer", "description": "Panelization columns (1..=32)." },
                    "panel_rows": { "type": "integer", "description": "Panelization rows (1..=32)." },
                    "panel_spacing_mm": { "type": "number", "description": "Gap between panel copies in mm." },
                    "extrude_mm": { "type": "number", "description": "3D extrusion or PCB thickness in mm." },
                    "mirror": { "type": "string", "description": "Mirror axis ('x' or 'y') around bounding-box center." },
                    "rotate_deg": { "type": "number", "description": "Rotate CCW around bounding-box center in degrees." }
                },
                "required": ["input", "output"]
            }
        },
        {
            "name": "cad_merge",
            "description": "Merge multiple 2D CAD, Gerber, Excellon drill, KiCad PCB, DXF, or G-Code files into one unified stackup (DXF, Gerber, KiCad PCB, SVG blueprint, OBJ/STL/GLB, or BOM JSON).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "inputs": { "type": "array", "items": { "type": "string" }, "description": "Ordered input CAD/PCB/CAM paths." },
                    "output": { "type": "string", "description": "Destination merged output path." },
                    "format": { "type": "string", "description": "Optional target format (default inferred from output or dxf)." }
                },
                "required": ["inputs", "output"]
            }
        },
        {
            "name": "music_convert",
            "description": "Inspect, transform (transpose, tempo BPM/scale, quantize, velocity normalize, track/drum filter, beat trim, humanize, track merge), render Piano-Roll SVG/PNG/PDF or polyphonic WAV/FLAC synth audio, extract timed LRC/SRT/VTT lyrics, and cross-convert 9 symbolic music formats (midi, musicxml, mxl, abc, lilypond, chordpro, rtttl, mml, midcsv).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": { "type": "string", "description": "Path to input music or MIDI file." },
                    "output": { "type": "string", "description": "Destination output path." },
                    "format": { "type": "string", "description": "Optional explicit target format." },
                    "transpose": { "type": "integer", "description": "Semitone shift (-48..=48) on non-percussion notes and chords." },
                    "bpm": { "type": "number", "description": "Target absolute tempo in BPM (20..=360)." },
                    "tempo_scale": { "type": "number", "description": "Tempo multiplier (0.25..=4.0)." },
                    "quantize": { "type": "integer", "description": "Grid division per whole note (4, 8, 12, 16, 24, 32)." },
                    "quantize_strength": { "type": "number", "description": "Quantize pull strength (0.0..=1.0)." },
                    "normalize_velocity": { "type": "integer", "description": "Target mean velocity (1..=127)." },
                    "keep_tracks": { "type": "array", "items": { "type": "string" }, "description": "Track name substrings or 1-based indices to keep." },
                    "strip_tracks": { "type": "array", "items": { "type": "string" }, "description": "Track name substrings or 1-based indices to drop." },
                    "strip_percussion": { "type": "boolean", "description": "Drop MIDI channel 10 percussion tracks." },
                    "trim_start_beats": { "type": "number", "description": "Start beat offset (quarter notes)." },
                    "trim_end_beats": { "type": "number", "description": "Optional exclusive end beat offset." },
                    "humanize_ms": { "type": "number", "description": "Deterministic timing jitter in ms (0..=100)." },
                    "humanize_vel": { "type": "integer", "description": "Deterministic velocity jitter (0..=64)." },
                    "merge_tracks": { "type": "boolean", "description": "Collapse all tracks into one multi-voice track." },
                    "swing": { "type": "number", "description": "Swing/shuffle ratio (0.0..=0.5, e.g. 0.33 for triplet swing)." },
                    "swing_grid": { "type": "integer", "description": "Swing subdivision grid (8 or 16)." },
                    "arpeggiate": { "type": "string", "description": "Break chords into arpeggios ('up', 'down', or 'up-down')." },
                    "arpeggiate_grid": { "type": "integer", "description": "Arpeggio step grid (8, 16, or 32)." }
                },
                "required": ["input", "output"]
            }
        },
        {
            "name": "music_merge",
            "description": "Merge multiple MIDI, MusicXML, MXL, ABC, LilyPond, ChordPro, RTTTL, MML, or Midicsv files into one multi-track score or MIDI sequence.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "inputs": { "type": "array", "items": { "type": "string" }, "description": "Ordered input music/MIDI paths." },
                    "output": { "type": "string", "description": "Destination merged output path." },
                    "format": { "type": "string", "description": "Optional target format (default inferred from output or midi)." }
                },
                "required": ["inputs", "output"]
            }
        },
        {
            "name": "archive_convert",
            "description": "Inspect, audit, transform (filter, strip OS junk, strip/add prefix, dedupe by path or SHA-256 content, reproducible normalize, recompress, flatten, inject SHA-256 manifest), render visual treemap SVG/PNG or JSON/CSV/Markdown/HTML inventory, and cross-convert 9 pure-Rust archive & package formats (zip, tar, tar.gz, gzip, cpio, ar, deb, whl, jar).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": { "type": "string", "description": "Path to input archive or software package." },
                    "output": { "type": "string", "description": "Destination output path." },
                    "format": { "type": "string", "description": "Optional explicit target format." },
                    "include": { "type": "array", "items": { "type": "string" }, "description": "Glob or substring patterns to keep." },
                    "exclude": { "type": "array", "items": { "type": "string" }, "description": "Glob or substring patterns to exclude." },
                    "strip_junk": { "type": "boolean", "description": "Strip .DS_Store, __MACOSX/, Thumbs.db, and ._ files." },
                    "strip_prefix": { "type": "string", "description": "Leading directory prefix to strip." },
                    "strip_components": { "type": "integer", "description": "Number of leading path components to strip." },
                    "add_prefix": { "type": "string", "description": "Root directory prefix to prepend." },
                    "dedupe": { "type": "boolean", "description": "Deduplicate entries by normalized path." },
                    "dedupe_content": { "type": "boolean", "description": "Deduplicate entries by identical SHA-256 content." },
                    "normalize": { "type": "boolean", "description": "Sanitize unsafe paths, sort entries, zero timestamps, normalize modes." },
                    "level": { "type": "integer", "description": "Compression level (0 = store, 1..=9 = DEFLATE/Gzip)." },
                    "flatten": { "type": "boolean", "description": "Flatten nested directories into top level." },
                    "flatten_sep": { "type": "string", "description": "Separator for flattened path segments." },
                    "manifest": { "type": "boolean", "description": "Inject deterministic export2-manifest.json with SHA-256 checksums." },
                    "rename_from": { "type": "string", "description": "Path substring or prefix to rename." },
                    "rename_to": { "type": "string", "description": "Replacement path string for rename_from." },
                    "chmod": { "type": "string", "description": "Octal POSIX mode to apply (e.g. '755' or '644')." },
                    "chmod_pattern": { "type": "string", "description": "Optional glob or substring filter for chmod." }
                },
                "required": ["input", "output"]
            }
        },
        {
            "name": "archive_merge",
            "description": "Merge multiple archives or software packages (zip, tar, tar.gz, gzip, cpio, ar, deb, whl, jar) into one unified container.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "inputs": { "type": "array", "items": { "type": "string" }, "description": "Ordered input archive or package paths." },
                    "output": { "type": "string", "description": "Destination merged archive path." },
                    "format": { "type": "string", "description": "Optional target format (default inferred from output or zip)." }
                },
                "required": ["inputs", "output"]
            }
        },
        {
            "name": "web_convert",
            "description": "Inspect, audit, transform (redact PII/tokens/IPs, strip tracking headers & utm_* params, strip MIME attachments, filter by query/sender/HTTP status, dedupe, sort, strip HTML, limit), render HTTP waterfall & privacy SVG/PNG or JSON/CSV/Markdown/HTML digest, and cross-convert 9 pure-Rust email, feed & web capture formats (eml, mbox, har, warc, rss, atom, jsonfeed, opml, mhtml).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": { "type": "string", "description": "Path to input email, feed, or web capture file." },
                    "output": { "type": "string", "description": "Destination output path." },
                    "format": { "type": "string", "description": "Optional explicit target format." },
                    "redact_pii": { "type": "boolean", "description": "Redact email addresses, Authorization/Cookie/Bearer/API tokens, and IPv4 addresses." },
                    "strip_headers": { "type": "array", "items": { "type": "string" }, "description": "Explicit HTTP/MIME header names to strip." },
                    "strip_tracking": { "type": "boolean", "description": "Strip tracking/routing headers and utm_* query parameters." },
                    "strip_attachments": { "type": "boolean", "description": "Strip MIME attachments from email or MHTML bundles." },
                    "keep_mime": { "type": "array", "items": { "type": "string" }, "description": "Optional MIME prefixes to keep when stripping attachments." },
                    "query": { "type": "string", "description": "Substring query matched across title, body, URL, and tags." },
                    "sender_or_domain": { "type": "string", "description": "Substring matched against sender/author or URL domain." },
                    "min_status": { "type": "integer", "description": "Minimum HTTP status code (inclusive)." },
                    "max_status": { "type": "integer", "description": "Maximum HTTP status code (inclusive)." },
                    "dedupe": { "type": "boolean", "description": "Deduplicate items by URL/GUID/Message-ID." },
                    "sort": { "type": "string", "description": "Sort key: date, title, duration, or size." },
                    "descending": { "type": "boolean", "description": "Sort descending when true." },
                    "strip_html": { "type": "boolean", "description": "Convert HTML bodies to clean plain text." },
                    "limit": { "type": "integer", "description": "Maximum number of items to retain." },
                    "canonicalize_urls": { "type": "boolean", "description": "Normalize URLs (lowercase scheme/host, strip default ports and trackers, sort query keys)." },
                    "strip_fragments": { "type": "boolean", "description": "Strip #fragment suffixes when canonicalizing URLs." },
                    "force_https": { "type": "boolean", "description": "Upgrade http:// links to https:// when canonicalizing URLs." },
                    "extract_links": { "type": "boolean", "description": "Extract all HTTP/HTTPS links into a flat link inventory." },
                    "unique_links": { "type": "boolean", "description": "Deduplicate extracted links (default true)." }
                },
                "required": ["input", "output"]
            }
        },
        {
            "name": "web_merge",
            "description": "Merge multiple email archives, syndication feeds, or web captures (eml, mbox, har, warc, rss, atom, jsonfeed, opml, mhtml) into one unified container.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "inputs": { "type": "array", "items": { "type": "string" }, "description": "Ordered input email, feed, or web capture paths." },
                    "output": { "type": "string", "description": "Destination merged output path." },
                    "format": { "type": "string", "description": "Optional target format (default inferred from output or mbox)." }
                },
                "required": ["inputs", "output"]
            }
        },
        {
            "name": "log_convert",
            "description": "Inspect, audit, transform (filter by severity/service/query/HTTP status, redact PII/tokens/IPs, dedupe or collapse stacks, sort, shift timestamps, extract key=value fields, deterministic sampling, limit), render timeline/flamegraph SVG/PNG or JSON/CSV/Markdown/HTML reports, and cross-convert 9 pure-Rust log & telemetry formats (syslog, cef, leef, clf, logfmt, otlp, ctrace, folded, prom).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": { "type": "string", "description": "Path to input log, security event, trace, flamegraph, or metric file." },
                    "output": { "type": "string", "description": "Destination output path." },
                    "format": { "type": "string", "description": "Optional explicit target format." },
                    "min_severity": { "type": "string", "description": "Minimum severity: trace, debug, info, warn, error, or fatal." },
                    "service": { "type": "string", "description": "Filter by service or host substring." },
                    "query": { "type": "string", "description": "Substring query matched across message, service, and fields." },
                    "min_status": { "type": "integer", "description": "Minimum HTTP status code." },
                    "max_status": { "type": "integer", "description": "Maximum HTTP status code." },
                    "redact_pii": { "type": "boolean", "description": "Redact emails, tokens/passwords, and IPv4s." },
                    "dedupe": { "type": "boolean", "description": "Deduplicate log entries or sum identical flamegraph stacks." },
                    "sort": { "type": "string", "description": "Sort key: timestamp, severity, duration, or value." },
                    "descending": { "type": "boolean", "description": "Sort descending when true." },
                    "time_shift_ms": { "type": "integer", "description": "Shift timestamps by signed milliseconds." },
                    "extract_fields": { "type": "boolean", "description": "Extract inline key=value fields from messages." },
                    "keep_fields": { "type": "array", "items": { "type": "string" }, "description": "Optional field keys to keep." },
                    "sample": { "type": "integer", "description": "Keep 1 in every N entries." },
                    "keep_errors": { "type": "boolean", "description": "Always retain ERROR/FATAL entries when sampling (default true)." },
                    "limit": { "type": "integer", "description": "Maximum number of entries to keep." },
                    "anonymize_ip": { "type": "integer", "description": "Subnet-preserving IPv4 anonymization prefix bits (8, 16, or 24)." },
                    "correlate_trace": { "type": "string", "description": "Order trace spans into parent-child DFS tree (pass 'all' or a specific trace_id)." },
                    "cluster_patterns": { "type": "integer", "description": "Collapse noisy logs into Drain-style pattern templates with count >= N." }
                },
                "required": ["input", "output"]
            }
        },
        {
            "name": "log_merge",
            "description": "Merge multiple log, trace, flamegraph, or metric streams (syslog, cef, leef, clf, logfmt, otlp, ctrace, folded, prom) into one unified output.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "inputs": { "type": "array", "items": { "type": "string" }, "description": "Ordered input log/telemetry paths." },
                    "output": { "type": "string", "description": "Destination merged output path." },
                    "format": { "type": "string", "description": "Optional target format (default inferred from output or logfmt)." }
                },
                "required": ["inputs", "output"]
            }
        },
        {
            "name": "sec_convert",
            "description": "Inspect, audit, transform (strip private keys, filter expired certs/JWTs, redact sensitive claims, dedupe, sort, normalize), render security SVG/PNG diagrams or JSON/CSV/Markdown/HTML reports, and cross-convert 9 pure-Rust security/PKI/SBOM formats (pem, der, csr, jwk, jwks, jwt, sshkey, pgp, sbom).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": { "type": "string", "description": "Path to input security/PKI/SBOM file." },
                    "output": { "type": "string", "description": "Destination output path." },
                    "format": { "type": "string", "description": "Optional explicit target format." },
                    "strip_private_keys": { "type": "boolean", "description": "Strip private key blocks and private JWK parameters." },
                    "filter_expired": { "type": "boolean", "description": "Drop expired certificates or JWTs." },
                    "now_epoch_secs": { "type": "integer", "description": "Optional Unix epoch seconds reference clock." },
                    "redact_claims": { "type": "boolean", "description": "Redact sensitive JWT claims and personal subjects." },
                    "dedupe": { "type": "boolean", "description": "Deduplicate items by SHA-256 fingerprint." },
                    "sort": { "type": "string", "description": "Sort key: name, expiry, kind, or fingerprint." },
                    "descending": { "type": "boolean" },
                    "normalize": { "type": "boolean", "description": "Canonicalize PEM labels, dedupe, and sort." },
                    "order_chain": { "type": "boolean", "description": "Order X.509 PEM certificate chains leaf -> intermediate -> root." },
                    "allow_license": { "type": "array", "items": { "type": "string" }, "description": "Allowed SPDX license substrings for SBOM filtering." },
                    "deny_license": { "type": "array", "items": { "type": "string" }, "description": "Denied SPDX license substrings for SBOM filtering (e.g. GPL, AGPL)." }
                },
                "required": ["input", "output"]
            }
        },
        {
            "name": "sec_merge",
            "description": "Merge multiple PEM cert chains, JWKs, SSH keys, PGP blocks, or CycloneDX/SPDX SBOMs into one unified bundle.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "inputs": { "type": "array", "items": { "type": "string" }, "description": "Ordered input security artifact paths." },
                    "output": { "type": "string", "description": "Destination merged bundle path." },
                    "format": { "type": "string", "description": "Optional target format (default pem)." }
                },
                "required": ["inputs", "output"]
            }
        },
        {
            "name": "net_convert",
            "description": "Inspect, audit, transform (filter by protocol/port/IP/action, GDPR subnet-preserving IPv4 anonymization including binary PCAP headers, dedupe/aggregate flows, sort, strip L7 payloads, limit), render network SVG/PNG diagrams or JSON/CSV/Markdown/HTML reports, and cross-convert 9 pure-Rust networking formats (pcap, pcapng, zone, hosts, netflow, zeek, iptables, haproxy, nginx).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": { "type": "string", "description": "Path to input packet capture, flow log, DNS zone, or proxy config." },
                    "output": { "type": "string", "description": "Destination output path." },
                    "format": { "type": "string", "description": "Optional explicit target format." },
                    "protocol": { "type": "string", "description": "Filter by protocol or DNS record type." },
                    "port": { "type": "integer", "description": "Filter by source or destination port." },
                    "ip_or_host": { "type": "string", "description": "Filter by IP or hostname substring." },
                    "action": { "type": "string", "description": "Filter by firewall action or proxy directive." },
                    "anonymize_ip": { "type": "integer", "description": "IPv4 anonymization prefix bits (8, 16, or 24)." },
                    "dedupe": { "type": "boolean", "description": "Deduplicate records or aggregate identical 5-tuple flows." },
                    "sort": { "type": "string", "description": "Sort key: timestamp, bytes, port, or name." },
                    "descending": { "type": "boolean" },
                    "strip_payload": { "type": "boolean", "description": "Truncate PCAP/PCAPNG packets to L3/L4 headers and scrub proxy secrets." },
                    "limit": { "type": "integer", "description": "Maximum records to retain." },
                    "bpf": { "type": "string", "description": "BPF-style boolean filter expression (e.g. 'tcp and port 443 and not icmp')." },
                    "extract_dns": { "type": "boolean", "description": "Extract dissected UDP/53 DNS queries or DNS zone records." }
                },
                "required": ["input", "output"]
            }
        },
        {
            "name": "net_merge",
            "description": "Merge multiple PCAP/PCAPNG captures, NetFlow/Zeek logs, DNS zones, hosts files, or firewall/proxy configs into one unified output.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "inputs": { "type": "array", "items": { "type": "string" }, "description": "Ordered input network file paths." },
                    "output": { "type": "string", "description": "Destination merged output path." },
                    "format": { "type": "string", "description": "Optional target format (default pcap)." }
                },
                "required": ["inputs", "output"]
            }
        },
        {
            "name": "devops_convert",
            "description": "Inspect, audit, transform (pin unpinned :latest images & @main GitHub Actions, redact hardcoded secrets, harden containers/K8s/Terraform/CI, filter, dedupe, sort), render architecture & schema SVG/PNG diagrams or JSON/CSV/Markdown/HTML reports, and cross-convert 9 pure-Rust Cloud/DevOps/Schema formats (dockerfile, compose, k8s, tf, openapi, graphql, proto, gha, helm).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": { "type": "string", "description": "Path to input Dockerfile, Compose, K8s, Terraform, OpenAPI, GraphQL, Protobuf, GitHub Actions, or Helm file." },
                    "output": { "type": "string", "description": "Destination output path." },
                    "format": { "type": "string", "description": "Optional explicit target format." },
                    "pin_versions": { "type": "string", "description": "Pin :latest/tagless images and @main CI refs to this version tag (default '1.0.0')." },
                    "redact_secrets": { "type": "boolean", "description": "Mask hardcoded secrets/tokens with ${REDACTED}." },
                    "harden": { "type": "boolean", "description": "Enforce non-root USER, drop privileged: true, add limits, narrow 0.0.0.0/0 and write-all." },
                    "kind": { "type": "string", "description": "Filter by item kind (Deployment, resource, endpoint, type, message, job)." },
                    "query": { "type": "string", "description": "Filter by name, image, or field substring." },
                    "dedupe": { "type": "boolean", "description": "Deduplicate items by (kind, name)." },
                    "sort": { "type": "string", "description": "Sort key: name, kind, risk, or deps (topological order)." },
                    "descending": { "type": "boolean" },
                    "extract_images": { "type": "boolean", "description": "Extract a deduplicated supply-chain BOM of container images, CI runners, and GitHub Actions refs." },
                    "validate_refs": { "type": "boolean", "description": "Prune dangling depends_on/needs/COPY --from refs, break cycles, and topologically sort items." }
                },
                "required": ["input", "output"]
            }
        },
        {
            "name": "devops_merge",
            "description": "Merge multiple Kubernetes manifests, Compose stacks, Terraform configs, OpenAPI/GraphQL/Protobuf schemas, or CI workflows into one unified output.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "inputs": { "type": "array", "items": { "type": "string" }, "description": "Ordered input DevOps/IaC/schema file paths." },
                    "output": { "type": "string", "description": "Destination merged output path." },
                    "format": { "type": "string", "description": "Optional target format (default k8s)." }
                },
                "required": ["inputs", "output"]
            }
        },
        {
            "name": "fin_convert",
            "description": "Inspect, reconcile, redact IBAN/account/PAN PII, categorize, convert currency, filter, dedupe, sort, render cashflow SVG/PNG charts or JSON/CSV/XLSX/Markdown/HTML reports, and cross-convert 9 pure-Rust Finance, Accounting & Banking formats (ofx, qif, mt940, camt053, pain001, ach, beancount, ledger, xbrl).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": { "type": "string", "description": "Path to input OFX, QIF, MT940, camt.053, pain.001, NACHA/ACH, Beancount, Ledger, or XBRL file." },
                    "output": { "type": "string", "description": "Destination output path." },
                    "format": { "type": "string", "description": "Optional explicit target format." },
                    "redact_pii": { "type": "boolean", "description": "Mask IBANs, account/routing numbers, PANs, and SSNs with ****." },
                    "reconcile": { "type": "boolean", "description": "Reconcile unbalanced double-entry postings and recompute closing balances." },
                    "categorize": { "type": "boolean", "description": "Auto-categorize transactions using deterministic merchant/memo rules." },
                    "currency": { "type": "string", "description": "Target ISO 4217 currency code (e.g. USD, EUR, GBP)." },
                    "rate": { "type": "number", "description": "Multiplicative FX rate for currency conversion (default 1.0)." },
                    "query": { "type": "string", "description": "Filter transactions by payee, memo, category, or account substring." },
                    "min_amount": { "type": "number" },
                    "max_amount": { "type": "number" },
                    "direction": { "type": "string", "description": "Direction filter: credit or debit." },
                    "dedupe": { "type": "boolean", "description": "Deduplicate repeated transactions sharing FITID or (date, amount, payee)." },
                    "sort": { "type": "string", "description": "Sort key: date, amount, payee, or category." },
                    "descending": { "type": "boolean" },
                    "trial_balance": { "type": "boolean", "description": "Aggregate transactions by category into a reconciled trial balance rollup." },
                    "split_tax": { "type": "number", "description": "Split gross transactions into net + tax entries at this percentage rate (e.g. 20.0)." },
                    "tax_account": { "type": "string", "description": "Destination tax category/account (default Expenses:Taxes)." }
                },
                "required": ["input", "output"]
            }
        },
        {
            "name": "fin_merge",
            "description": "Merge multiple bank statements, payment batches, double-entry ledgers, or XBRL filings into one reconciled output.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "inputs": { "type": "array", "items": { "type": "string" }, "description": "Ordered input finance/accounting file paths." },
                    "output": { "type": "string", "description": "Destination merged output path." },
                    "format": { "type": "string", "description": "Optional target format (default ofx)." }
                },
                "required": ["inputs", "output"]
            }
        },
        {
            "name": "acad_convert",
            "description": "Inspect, validate DOI/ORCID/ISBN/ISSN checksums, deduplicate, normalize, strip LaTeX/Org drafts, double-blind anonymize authors, filter, sort, compact RDF/GraphML graphs, render citation-graph SVG/PNG diagrams, and cross-convert 9 pure-Rust Academic & Knowledge Graph formats (bib, ris, csljson, enw, tex, org, ttl, jsonld, graphml).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": { "type": "string", "description": "Path to input BibTeX, RIS, CSL-JSON, EndNote, LaTeX, Org-mode, RDF Turtle, JSON-LD, or GraphML file." },
                    "output": { "type": "string", "description": "Destination output path." },
                    "format": { "type": "string", "description": "Optional explicit target format." },
                    "dedupe": { "type": "boolean", "description": "Deduplicate citations, RDF triples, and graph edges." },
                    "normalize": { "type": "boolean", "description": "Normalize DOIs, ORCIDs, author names, citation keys, and RDF prefixes." },
                    "strip_drafts": { "type": "boolean", "description": "Strip LaTeX comments, \\todo/\\fixme/\\draft macros, and Org TODO/COMMENT draft sections." },
                    "min_year": { "type": "integer", "description": "Inclusive minimum publication year." },
                    "max_year": { "type": "integer", "description": "Inclusive maximum publication year." },
                    "entry_type": { "type": "string", "description": "Filter by entry type or RDF predicate/label." },
                    "sort": { "type": "string", "description": "Sort key: year, author, title, or key." },
                    "descending": { "type": "boolean" },
                    "redact_authors": { "type": "boolean", "description": "Anonymize author names and ORCIDs for double-blind review." },
                    "compact_graph": { "type": "boolean", "description": "Prune self-loops, duplicate edges, orphan nodes, and unused RDF prefixes." },
                    "style": { "type": "string", "description": "Citation style for Markdown/HTML export: apa, ieee, or chicago." },
                    "prune_broken_cites": { "type": "boolean", "description": "Strip unresolved \\cite{key} and [cite:@key] references missing from the bibliography." }
                },
                "required": ["input", "output"]
            }
        },
        {
            "name": "acad_merge",
            "description": "Merge multiple bibliographies, manuscripts, or RDF/GraphML knowledge graphs into one deduplicated output.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "inputs": { "type": "array", "items": { "type": "string" }, "description": "Ordered input academic/citation/knowledge-graph file paths." },
                    "output": { "type": "string", "description": "Destination merged output path." },
                    "format": { "type": "string", "description": "Optional target format (default bib)." }
                },
                "required": ["inputs", "output"]
            }
        },
        {
            "name": "ml_convert",
            "description": "Inspect, scan NaN/Inf weights & VRAM footprint, redact dataset PII/secrets, deduplicate, convert OpenAI/ShareGPT/Alpaca/DPO chat schemas, filter examples, edit/strip tensor metadata, project 4/8/16-bit quantization, render parameter/eval SVG/PNG charts, and cross-convert 9 pure-Rust AI/ML formats (gguf, safetensors, onnx, npy, hftok, chatjsonl, modelcard, mleval, peft).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": { "type": "string", "description": "Path to input GGUF, Safetensors, ONNX, NumPy .npy, HF Tokenizer, Chat/SFT JSONL, Model Card, ML Eval, or PEFT/LoRA config file." },
                    "output": { "type": "string", "description": "Destination output path." },
                    "format": { "type": "string", "description": "Optional explicit target format." },
                    "redact_pii": { "type": "boolean", "description": "Mask emails, API keys, secrets, SSNs, and IPs in ML datasets and metadata." },
                    "dedupe": { "type": "boolean", "description": "Deduplicate examples, tensors, vocabulary entries, or eval tasks." },
                    "chat_schema": { "type": "string", "description": "Target chat dataset schema: openai, sharegpt, alpaca, or dpo." },
                    "role": { "type": "string", "description": "Require message role: system, user, or assistant." },
                    "min_tokens": { "type": "integer" },
                    "max_tokens": { "type": "integer" },
                    "query": { "type": "string", "description": "Case-insensitive substring filter." },
                    "strip_metadata": { "type": "boolean" },
                    "meta_key": { "type": "string" },
                    "meta_value": { "type": "string" },
                    "quantize_bits": { "type": "integer", "description": "Target bit width for VRAM projection: 4, 8, or 16." },
                    "sort": { "type": "string", "description": "Sort key: name, params, tokens, or score." },
                    "descending": { "type": "boolean" },
                    "sanitize_nan": { "type": "boolean", "description": "Replace non-finite (NaN/Inf) float weights (F32/F64/F16/BF16) and eval scores with 0.0." },
                    "truncate_tokens": { "type": "integer", "description": "Truncate oversized chat/SFT/DPO example messages to fit within this approximate token budget." }
                },
                "required": ["input", "output"]
            }
        },
        {
            "name": "ml_merge",
            "description": "Merge multiple AI/ML datasets, model weight headers, tokenizers, or eval reports into one deduplicated output.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "inputs": { "type": "array", "items": { "type": "string" }, "description": "Ordered input AI/ML file paths." },
                    "output": { "type": "string", "description": "Destination merged output path." },
                    "format": { "type": "string", "description": "Optional target format (default chatjsonl)." }
                },
                "required": ["inputs", "output"]
            }
        },
        {
            "name": "med_convert",
            "description": "Inspect, HIPAA Safe Harbor de-identify, normalize clinical SI/UCUM units, filter abnormal labs or biosignal channels, trim EDF/WFDB waveforms, window/level DICOM/NIfTI axial slices, strip clinical notes/private tags, render clinical/ECG/imaging SVG/PNG charts, and cross-convert 9 pure-Rust healthcare & medical formats (dcm, hl7, fhirjson, fhirndjson, cda, edf, nii, hea, astm).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": { "type": "string", "description": "Path to input DICOM, HL7 v2, FHIR R4 JSON/NDJSON, C-CDA, EDF, NIfTI-1, WFDB .hea, or ASTM E1394 file." },
                    "output": { "type": "string", "description": "Destination output path." },
                    "format": { "type": "string", "description": "Optional explicit target format." },
                    "deidentify_hipaa": { "type": "boolean", "description": "Redact HIPAA Safe Harbor 18 identifiers across patients, metadata, DICOM tags, and notes." },
                    "code": { "type": "string", "description": "Filter observations by LOINC/test code or display substring." },
                    "abnormal_only": { "type": "boolean" },
                    "min_value": { "type": "number" },
                    "max_value": { "type": "number" },
                    "query": { "type": "string" },
                    "channels": { "type": "array", "items": { "type": "string" }, "description": "EDF/WFDB channel labels to keep (or drop)." },
                    "drop_channels": { "type": "boolean" },
                    "start_secs": { "type": "number" },
                    "end_secs": { "type": "number" },
                    "normalize_units": { "type": "boolean", "description": "Convert degF->Cel, lb->kg, and glucose/cholesterol mg/dL->mmol/L." },
                    "window_center": { "type": "number" },
                    "window_width": { "type": "number" },
                    "strip_notes": { "type": "boolean" },
                    "sort": { "type": "string", "description": "Sort key: code, value, time, or name." },
                    "descending": { "type": "boolean" },
                    "flag_abnormal": { "type": "boolean", "description": "Evaluate numeric observations against reference ranges and update abnormal flags." },
                    "resample_hz": { "type": "number", "description": "Linearly resample EDF/WFDB biosignal channels to target Hz (1..10000)." }
                },
                "required": ["input", "output"]
            }
        },
        {
            "name": "med_merge",
            "description": "Merge multiple clinical records (HL7, FHIR, C-CDA, ASTM, DICOM/EDF metadata) into one deduplicated output.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "inputs": { "type": "array", "items": { "type": "string" }, "description": "Ordered input medical file paths." },
                    "output": { "type": "string", "description": "Destination merged output path." },
                    "format": { "type": "string", "description": "Optional target format (default fhirjson)." }
                },
                "required": ["inputs", "output"]
            }
        },
        {
            "name": "game_convert",
            "description": "Inspect, strip hidden layers, scale MagicaVoxel voxels, trim/resample BVH mocap & Aseprite frames, quantize palettes, prune unused nodes/regions, normalize MTL PBR scalars/paths, render isometric/rig/atlas SVG/PNG charts, and cross-convert 9 pure-Rust game dev formats (vox, bvh, tmx, ldtk, aseprite, fnt, atlas, mtl, yarn).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": { "type": "string", "description": "Path to input VOX, BVH, TMX, LDtk, Aseprite, BMFont, Atlas, MTL, or Yarn file." },
                    "output": { "type": "string", "description": "Destination output path." },
                    "format": { "type": "string", "description": "Optional explicit target format." },
                    "strip_hidden_layers": { "type": "boolean" },
                    "scale_voxels": { "type": "number" },
                    "start_frame": { "type": "integer" },
                    "end_frame": { "type": "integer" },
                    "resample_fps": { "type": "number" },
                    "prune_unused": { "type": "boolean" },
                    "quantize_palette": { "type": "integer" },
                    "query": { "type": "string" },
                    "min_size": { "type": "integer" },
                    "normalize_pbr": { "type": "boolean" },
                    "strip_comments": { "type": "boolean" },
                    "sort": { "type": "string", "description": "Sort key: name, size, or id." },
                    "descending": { "type": "boolean" }
                },
                "required": ["input", "output"]
            }
        },
        {
            "name": "game_merge",
            "description": "Merge multiple game assets (atlases, PBR materials, dialogue scripts, tilemaps, or voxels) into one deduplicated output.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "inputs": { "type": "array", "items": { "type": "string" }, "description": "Ordered input game asset file paths." },
                    "output": { "type": "string", "description": "Destination merged output path." },
                    "format": { "type": "string", "description": "Optional target format (default atlas)." }
                },
                "required": ["inputs", "output"]
            }
        },
        {
            "name": "telemetry_convert",
            "description": "Inspect, filter CAN IDs/ROS topics, downsample/rebase timestamps, anonymize GPS PII, clamp drone/robot limits, strip CAN errors/bad NMEA checksums, audit URDF/SDF joints, normalize units to SI, render kinematic/trajectory/bus SVG/PNG dashboards, and cross-convert 9 pure-Rust automotive/robotics/IoT formats (dbc, canasc, candump, mcap, urdf, gsdf, nmea, influxlp, waypoints).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": { "type": "string", "description": "Path to input DBC, CAN ASC, SocketCAN, MCAP, URDF, Gazebo SDF, NMEA, InfluxDB LP, or MAVLink waypoints file." },
                    "output": { "type": "string", "description": "Destination output path." },
                    "format": { "type": "string", "description": "Optional explicit target format." },
                    "can_ids": { "type": "array", "items": { "type": "string" } },
                    "topics": { "type": "array", "items": { "type": "string" } },
                    "query": { "type": "string" },
                    "resample_hz": { "type": "number" },
                    "rebase_time": { "type": "number" },
                    "anonymize_gps": { "type": "integer" },
                    "max_altitude_m": { "type": "number" },
                    "max_speed_mps": { "type": "number" },
                    "max_effort": { "type": "number" },
                    "strip_errors": { "type": "boolean" },
                    "normalize_units": { "type": "boolean" },
                    "audit_robot": { "type": "boolean" },
                    "strip_metadata": { "type": "boolean" },
                    "sort": { "type": "string", "description": "Sort key: time, id, or name." },
                    "descending": { "type": "boolean" }
                },
                "required": ["input", "output"]
            }
        },
        {
            "name": "telemetry_merge",
            "description": "Merge multiple automotive, robotics, CAN bus, ROS 2 MCAP, URDF, GNSS, or InfluxDB LP telemetry files into one output.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "inputs": { "type": "array", "items": { "type": "string" }, "description": "Ordered input telemetry/robotics file paths." },
                    "output": { "type": "string", "description": "Destination merged output path." },
                    "format": { "type": "string", "description": "Optional target format (default candump)." }
                },
                "required": ["inputs", "output"]
            }
        }
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn read_message_rejects_oversized_or_malformed_content_length_without_panic() {
        let mut huge = Cursor::new(b"Content-Length: 999999999999999\r\n\r\n".to_vec());
        assert!(matches!(
            read_message(&mut huge),
            Err(e) if e.kind() == io::ErrorKind::InvalidData
        ));

        let mut bad = Cursor::new(b"Content-Length: not-a-number\r\n\r\n".to_vec());
        assert!(matches!(
            read_message(&mut bad),
            Err(e) if e.kind() == io::ErrorKind::InvalidData
        ));
    }
}
