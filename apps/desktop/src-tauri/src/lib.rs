//! Tauri v2 backend exposing `export2-core` inspection, live preview, batch execution, and watching.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use base64::Engine as _;
use export2_core::{
    AssetInspection, BatchReport, ExecutionMode, Format, Operation, OutputSpec, Recipe, WatchEvent,
    inspect_bytes, process_bytes, run_adhoc, run_recipe, watch_folder,
};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};

/// Shared runtime state holding an active folder watcher handle, if running.
#[derive(Default)]
struct WatcherState {
    active: Mutex<Option<ActiveWatcher>>,
}

struct ActiveWatcher {
    stop_flag: Arc<AtomicBool>,
    watch_dir: PathBuf,
    output_dir: PathBuf,
    _handle: JoinHandle<()>,
}

/// Payload returned to the frontend when inspecting or previewing an asset.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct InspectResponse {
    inspection: AssetInspection,
    preview_data_url: Option<String>,
}

/// Payload returned to the frontend for a live Before/After preview.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct PreviewResponse {
    source_format: Format,
    output_format: Format,
    before: AssetInspection,
    after: AssetInspection,
    before_data_url: Option<String>,
    after_data_url: Option<String>,
    after_text_snippet: Option<String>,
    applied_ops: Vec<String>,
    elapsed_ms: u64,
}

/// Request payload for `preview_pipeline`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PreviewRequest {
    bytes_base64: Option<String>,
    file_path: Option<String>,
    file_name: Option<String>,
    ops: Vec<Operation>,
    target_format: Option<Format>,
    quality: Option<u8>,
}

/// Request payload for `export_single`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExportSingleRequest {
    file_path: String,
    output_dir: String,
    ops: Vec<Operation>,
    spec: OutputSpec,
}

/// Single queued asset descriptor for `export_batch_files`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BatchQueueItem {
    id: String,
    file_name: String,
    file_path: Option<String>,
    bytes_base64: Option<String>,
    target_format: Option<Format>,
}

/// Request payload for `export_batch_files`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExportBatchFilesRequest {
    items: Vec<BatchQueueItem>,
    output_dir: String,
    ops: Vec<Operation>,
    quality: Option<u8>,
}

/// Per-item outcome for `export_batch_files`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct BatchItemOutcome {
    id: String,
    file_name: String,
    output_path: Option<String>,
    input_bytes: usize,
    output_bytes: usize,
    elapsed_ms: u64,
    error: Option<String>,
}

/// Request payload for `run_batch_recipe`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BatchRequest {
    recipe: Recipe,
    input_dir: String,
    output_dir: String,
    dry_run: bool,
}

/// Request payload for `start_watch`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StartWatchRequest {
    recipe: Recipe,
    watch_dir: String,
    output_dir: String,
}

/// Emitted over Tauri events as the watcher processes files.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct WatchLogPayload {
    status: String,
    input: String,
    output: Option<String>,
    detail: String,
    elapsed_ms: Option<u64>,
}

/// Current watcher status snapshot.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct WatchStatus {
    running: bool,
    watch_dir: Option<String>,
    output_dir: Option<String>,
}

#[tauri::command]
#[expect(clippy::needless_pass_by_value, reason = "required by tauri::command")]
fn inspect_asset(
    bytes_base64: Option<String>,
    file_path: Option<String>,
    file_name: Option<String>,
) -> Result<InspectResponse, String> {
    let (bytes, hint) = load_input_bytes(
        bytes_base64.as_deref(),
        file_path.as_deref(),
        file_name.as_deref(),
    )?;
    let inspection = inspect_bytes(&bytes, hint.as_deref()).map_err(|e| e.to_string())?;
    let preview_data_url = build_preview_url(&bytes, inspection.format);
    Ok(InspectResponse {
        inspection,
        preview_data_url,
    })
}

#[tauri::command]
#[expect(clippy::needless_pass_by_value, reason = "required by tauri::command")]
fn preview_pipeline(req: PreviewRequest) -> Result<PreviewResponse, String> {
    let (bytes, hint) = load_input_bytes(
        req.bytes_base64.as_deref(),
        req.file_path.as_deref(),
        req.file_name.as_deref(),
    )?;
    let processed = process_bytes(
        &bytes,
        hint.as_deref(),
        &req.ops,
        req.target_format,
        req.quality,
    )
    .map_err(|e| e.to_string())?;

    let before_data_url = build_preview_url(&bytes, processed.source_format);
    let after_data_url = build_preview_url(&processed.bytes, processed.output_format);
    let after_text_snippet = match processed.output_format {
        Format::Svg | Format::Lottie | Format::Gltf | Format::Obj => {
            let text = String::from_utf8_lossy(&processed.bytes);
            Some(text.chars().take(1800).collect())
        }
        _ => None,
    };

    Ok(PreviewResponse {
        source_format: processed.source_format,
        output_format: processed.output_format,
        before: processed.before,
        after: processed.after,
        before_data_url,
        after_data_url,
        after_text_snippet,
        applied_ops: processed.applied_ops,
        elapsed_ms: processed.elapsed_ms,
    })
}

#[tauri::command]
fn export_single(req: ExportSingleRequest) -> Result<export2_core::FileReport, String> {
    run_adhoc(
        &PathBuf::from(req.file_path),
        &PathBuf::from(req.output_dir),
        &req.ops,
        &req.spec,
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
#[expect(clippy::needless_pass_by_value, reason = "required by tauri::command")]
fn export_batch_files(req: ExportBatchFilesRequest) -> Result<Vec<BatchItemOutcome>, String> {
    let out_dir = PathBuf::from(&req.output_dir);
    fs::create_dir_all(&out_dir).map_err(|e| format!("failed to create output dir: {e}"))?;

    let outcomes: Vec<BatchItemOutcome> = req
        .items
        .par_iter()
        .map(|item| {
            let loaded = load_input_bytes(
                item.bytes_base64.as_deref(),
                item.file_path.as_deref(),
                Some(item.file_name.as_str()),
            );
            let (bytes, hint) = match loaded {
                Ok(v) => v,
                Err(err) => {
                    return BatchItemOutcome {
                        id: item.id.clone(),
                        file_name: item.file_name.clone(),
                        output_path: None,
                        input_bytes: 0,
                        output_bytes: 0,
                        elapsed_ms: 0,
                        error: Some(err),
                    };
                }
            };
            match process_bytes(
                &bytes,
                hint.as_deref(),
                &req.ops,
                item.target_format,
                req.quality,
            ) {
                Ok(processed) => {
                    let stem = PathBuf::from(&item.file_name)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("asset")
                        .to_owned();
                    let dest = out_dir.join(format!("{stem}.{}", processed.output_format.extension()));
                    match fs::write(&dest, &processed.bytes) {
                        Ok(()) => BatchItemOutcome {
                            id: item.id.clone(),
                            file_name: item.file_name.clone(),
                            output_path: Some(dest.display().to_string()),
                            input_bytes: processed.before.byte_size,
                            output_bytes: processed.after.byte_size,
                            elapsed_ms: processed.elapsed_ms,
                            error: None,
                        },
                        Err(err) => BatchItemOutcome {
                            id: item.id.clone(),
                            file_name: item.file_name.clone(),
                            output_path: None,
                            input_bytes: processed.before.byte_size,
                            output_bytes: 0,
                            elapsed_ms: processed.elapsed_ms,
                            error: Some(err.to_string()),
                        },
                    }
                }
                Err(err) => BatchItemOutcome {
                    id: item.id.clone(),
                    file_name: item.file_name.clone(),
                    output_path: None,
                    input_bytes: bytes.len(),
                    output_bytes: 0,
                    elapsed_ms: 0,
                    error: Some(err.to_string()),
                },
            }
        })
        .collect();

    Ok(outcomes)
}

#[tauri::command]
fn run_batch_recipe(req: BatchRequest) -> Result<BatchReport, String> {
    let mode = if req.dry_run {
        ExecutionMode::DryRun
    } else {
        ExecutionMode::Apply
    };
    run_recipe(
        &req.recipe,
        &PathBuf::from(req.input_dir),
        &PathBuf::from(req.output_dir),
        mode,
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
#[expect(clippy::needless_pass_by_value, reason = "required by tauri::command")]
fn recipe_to_yaml(recipe: Recipe) -> Result<String, String> {
    recipe.to_yaml_string().map_err(|e| e.to_string())
}

#[tauri::command]
#[expect(clippy::needless_pass_by_value, reason = "required by tauri::command")]
fn start_watch(
    app: AppHandle,
    state: State<'_, WatcherState>,
    req: StartWatchRequest,
) -> Result<WatchStatus, String> {
    req.recipe.validate().map_err(|e| e.to_string())?;
    stop_active_watcher(&state);

    let watch_dir = PathBuf::from(&req.watch_dir);
    let output_dir = PathBuf::from(&req.output_dir);
    if !watch_dir.exists() {
        return Err(format!("watch folder does not exist: {}", req.watch_dir));
    }

    let stop_flag = Arc::new(AtomicBool::new(false));
    let thread_stop = Arc::clone(&stop_flag);
    let thread_watch = watch_dir.clone();
    let thread_out = output_dir.clone();
    let recipe = req.recipe;

    let handle = thread::spawn(move || {
        let res = watch_folder(&recipe, &thread_watch, &thread_out, &thread_stop, |ev| {
            let payload = match ev {
                WatchEvent::Processed(rep) => WatchLogPayload {
                    status: "ok".to_owned(),
                    input: rep.input.display().to_string(),
                    output: Some(rep.output.display().to_string()),
                    detail: format!(
                        "{} -> {} ({})",
                        rep.source_format,
                        rep.output_format,
                        rep.applied_ops.join(", ")
                    ),
                    elapsed_ms: Some(rep.elapsed_ms),
                },
                WatchEvent::Failed { path, error } => WatchLogPayload {
                    status: "error".to_owned(),
                    input: path.display().to_string(),
                    output: None,
                    detail: error,
                    elapsed_ms: None,
                },
            };
            let _ = app.emit("export2://watch-event", payload);
        });
        if let Err(err) = res {
            let _ = app.emit(
                "export2://watch-event",
                WatchLogPayload {
                    status: "error".to_owned(),
                    input: thread_watch.display().to_string(),
                    output: None,
                    detail: err.to_string(),
                    elapsed_ms: None,
                },
            );
        }
    });

    #[expect(clippy::expect_used, reason = "mutex poisoning is unrecoverable")]
    let mut guard = state.active.lock().expect("watcher lock poisoned");
    *guard = Some(ActiveWatcher {
        stop_flag,
        watch_dir: watch_dir.clone(),
        output_dir: output_dir.clone(),
        _handle: handle,
    });

    Ok(WatchStatus {
        running: true,
        watch_dir: Some(watch_dir.display().to_string()),
        output_dir: Some(output_dir.display().to_string()),
    })
}

#[tauri::command]
#[expect(clippy::needless_pass_by_value, reason = "required by tauri::command")]
fn stop_watch(state: State<'_, WatcherState>) -> WatchStatus {
    stop_active_watcher(&state);
    WatchStatus {
        running: false,
        watch_dir: None,
        output_dir: None,
    }
}

#[tauri::command]
#[expect(clippy::needless_pass_by_value, reason = "required by tauri::command")]
fn watch_status(state: State<'_, WatcherState>) -> WatchStatus {
    #[expect(clippy::expect_used, reason = "mutex poisoning is unrecoverable")]
    let guard = state.active.lock().expect("watcher lock poisoned");
    match guard.as_ref() {
        Some(active) => WatchStatus {
            running: true,
            watch_dir: Some(active.watch_dir.display().to_string()),
            output_dir: Some(active.output_dir.display().to_string()),
        },
        None => WatchStatus {
            running: false,
            watch_dir: None,
            output_dir: None,
        },
    }
}

fn stop_active_watcher(state: &WatcherState) {
    #[expect(clippy::expect_used, reason = "mutex poisoning is unrecoverable")]
    let mut guard = state.active.lock().expect("watcher lock poisoned");
    if let Some(active) = guard.take() {
        active.stop_flag.store(true, Ordering::Relaxed);
    }
}

fn load_input_bytes(
    bytes_base64: Option<&str>,
    file_path: Option<&str>,
    file_name: Option<&str>,
) -> Result<(Vec<u8>, Option<PathBuf>), String> {
    if let Some(b64) = bytes_base64 {
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(b64)
            .map_err(|e| format!("invalid base64 payload: {e}"))?;
        let hint = file_name.or(file_path).map(PathBuf::from);
        return Ok((decoded, hint));
    }
    if let Some(path) = file_path {
        let path_buf = PathBuf::from(path);
        let bytes = fs::read(&path_buf)
            .map_err(|e| format!("failed to read {}: {e}", path_buf.display()))?;
        return Ok((bytes, Some(path_buf)));
    }
    Err("either filePath or bytesBase64 must be provided".to_owned())
}

fn build_preview_url(bytes: &[u8], format: Format) -> Option<String> {
    match format {
        Format::Png | Format::Jpeg | Format::Webp | Format::Gif | Format::Ico | Format::Svg => {
            let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
            Some(format!("data:{};base64,{encoded}", format.mime_type()))
        }
        Format::Psd
        | Format::Icns
        | Format::Tiff
        | Format::Tga
        | Format::Heic
        | Format::Jp2
        | Format::Avif
        | Format::Jxl
        | Format::Dng
        | Format::Cr2
        | Format::Nef
        | Format::Arw
        | Format::Pdf
        | Format::Markdown
        | Format::Docx
        | Format::Pptx
        | Format::Epub
        | Format::Rtf
        | Format::Csv
        | Format::Tsv
        | Format::Xlsx
        | Format::JsonData
        | Format::Jsonl
        | Format::Yaml
        | Format::Toml
        | Format::XmlData
        | Format::Sql => {
            // Render studio/RAW/document/data formats to PNG for instant native preview.
            let hint_name = format!("preview.{}", format.extension());
            let png = process_bytes(
                bytes,
                Some(std::path::Path::new(&hint_name)),
                &[],
                Some(Format::Png),
                None,
            )
            .ok()?;
            let encoded = base64::engine::general_purpose::STANDARD.encode(&png.bytes);
            Some(format!("data:image/png;base64,{encoded}"))
        }
        Format::Lottie | Format::Glb | Format::Gltf | _ => None,
    }
}

#[tauri::command]
fn macos_status() -> export2_core::MacOsCapabilities {
    export2_core::probe_capabilities()
}

#[tauri::command]
fn macos_reveal_in_finder(path: String) -> Result<(), String> {
    export2_core::macos::reveal_in_finder(&PathBuf::from(path)).map_err(|e| e.to_string())
}

#[tauri::command]
#[expect(clippy::needless_pass_by_value, reason = "required by tauri::command")]
fn macos_notify(title: String, body: String) -> Result<(), String> {
    export2_core::macos::send_notification(&title, &body).map_err(|e| e.to_string())
}

#[tauri::command]
#[expect(clippy::needless_pass_by_value, reason = "required by tauri::command")]
fn macos_install_quick_action(name: String, yaml: String) -> Result<String, String> {
    let home = std::env::var("HOME").map_err(|e| e.to_string())?;
    let recipes_dir = PathBuf::from(&home).join(".config/export2/recipes");
    fs::create_dir_all(&recipes_dir).map_err(|e| e.to_string())?;
    let slug: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
        .collect();
    let recipe_path = recipes_dir.join(format!("{}.yaml", slug.trim_matches('-')));
    fs::write(&recipe_path, yaml).map_err(|e| e.to_string())?;

    let safe_name = name.replace(['/', ':'], "-");
    let bundle = PathBuf::from(&home)
        .join("Library/Services")
        .join(format!("{safe_name}.workflow"));
    let contents = bundle.join("Contents");
    fs::create_dir_all(&contents).map_err(|e| e.to_string())?;
    let (info_plist, doc_wflow) =
        export2_core::generate_quick_action_files(&safe_name, &recipe_path.display().to_string());
    fs::write(contents.join("Info.plist"), info_plist).map_err(|e| e.to_string())?;
    fs::write(contents.join("document.wflow"), doc_wflow).map_err(|e| e.to_string())?;
    let _ = export2_core::macos::send_notification(
        "Export2 Quick Action Installed",
        &format!("Right-click any file in Finder -> Quick Actions -> {safe_name}"),
    );
    Ok(bundle.display().to_string())
}

#[tauri::command]
#[expect(clippy::needless_pass_by_value, reason = "required by tauri::command")]
fn macos_install_launch_agent(
    name: String,
    yaml: String,
    watch_dir: String,
    output_dir: String,
) -> Result<String, String> {
    let home = std::env::var("HOME").map_err(|e| e.to_string())?;
    let recipes_dir = PathBuf::from(&home).join(".config/export2/recipes");
    fs::create_dir_all(&recipes_dir).map_err(|e| e.to_string())?;
    let slug: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
        .collect();
    let clean_slug = slug.trim_matches('-');
    let recipe_path = recipes_dir.join(format!("{clean_slug}.yaml"));
    fs::write(&recipe_path, yaml).map_err(|e| e.to_string())?;

    let agents_dir = PathBuf::from(&home).join("Library/LaunchAgents");
    fs::create_dir_all(&agents_dir).map_err(|e| e.to_string())?;
    let plist_path = agents_dir.join(format!("dev.export2.watch.{clean_slug}.plist"));
    let plist = export2_core::generate_launch_agent_plist(
        &name,
        &recipe_path.display().to_string(),
        &watch_dir,
        &output_dir,
    );
    fs::write(&plist_path, plist).map_err(|e| e.to_string())?;
    let _ = export2_core::macos::send_notification(
        "Export2 LaunchAgent Installed",
        &format!("Saved {}", plist_path.display()),
    );
    Ok(plist_path.display().to_string())
}

#[tauri::command]
#[expect(clippy::needless_pass_by_value, reason = "required by tauri::command")]
fn macos_install_raycast_script(
    name: String,
    yaml: String,
    output_dir: String,
) -> Result<String, String> {
    let home = std::env::var("HOME").map_err(|e| e.to_string())?;
    let recipes_dir = PathBuf::from(&home).join(".config/export2/recipes");
    fs::create_dir_all(&recipes_dir).map_err(|e| e.to_string())?;
    let slug: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
        .collect();
    let clean_slug = slug.trim_matches('-');
    let recipe_path = recipes_dir.join(format!("{clean_slug}.yaml"));
    fs::write(&recipe_path, yaml).map_err(|e| e.to_string())?;

    let scripts_dir = PathBuf::from(&home).join(".config/export2/raycast");
    fs::create_dir_all(&scripts_dir).map_err(|e| e.to_string())?;
    let script_path = scripts_dir.join(format!("export2-{clean_slug}.sh"));
    let script = export2_core::generate_raycast_script(
        &name,
        &recipe_path.display().to_string(),
        &output_dir,
    );
    fs::write(&script_path, script).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        if let Ok(meta) = fs::metadata(&script_path) {
            let mut perms = meta.permissions();
            perms.set_mode(0o755);
            let _ = fs::set_permissions(&script_path, perms);
        }
    }
    Ok(script_path.display().to_string())
}

#[tauri::command]
fn macos_apple_ml_probe() -> Result<export2_core::AppleMlProbe, String> {
    export2_core::macos::apple_ml_probe().map_err(|e| e.to_string())
}

#[tauri::command]
#[expect(clippy::needless_pass_by_value, reason = "required by tauri::command")]
fn macos_vision_ocr(bytes_base64: String) -> Result<export2_core::VisionOcrResult, String> {
    let raw = base64::engine::general_purpose::STANDARD
        .decode(bytes_base64.trim())
        .map_err(|e| e.to_string())?;
    let png = process_bytes(&raw, None, &[], Some(Format::Png), None).map_err(|e| e.to_string())?;
    export2_core::macos::vision_ocr_png(&png.bytes).map_err(|e| e.to_string())
}

#[tauri::command]
#[expect(clippy::needless_pass_by_value, reason = "required by tauri::command")]
fn macos_vision_classify(
    bytes_base64: String,
    top: Option<usize>,
) -> Result<export2_core::VisionClassifyResult, String> {
    let raw = base64::engine::general_purpose::STANDARD
        .decode(bytes_base64.trim())
        .map_err(|e| e.to_string())?;
    let png = process_bytes(&raw, None, &[], Some(Format::Png), None).map_err(|e| e.to_string())?;
    export2_core::macos::vision_classify_png(&png.bytes, top.unwrap_or(6))
        .map_err(|e| e.to_string())
}

/// Starts the Tauri v2 desktop runtime for Export².
#[expect(
    clippy::expect_used,
    reason = "Tauri application bootstrap failure is fatal"
)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(WatcherState::default())
        .invoke_handler(tauri::generate_handler![
            inspect_asset,
            preview_pipeline,
            export_single,
            export_batch_files,
            run_batch_recipe,
            recipe_to_yaml,
            start_watch,
            stop_watch,
            watch_status,
            macos_status,
            macos_reveal_in_finder,
            macos_notify,
            macos_install_quick_action,
            macos_install_launch_agent,
            macos_install_raycast_script,
            macos_apple_ml_probe,
            macos_vision_ocr,
            macos_vision_classify,
        ])
        .run(tauri::generate_context!())
        .expect("error running Export² desktop application");
}
