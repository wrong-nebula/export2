//! Zero-dependency headless HTTP/1.1 media job server (`export2 serve`).
//!
//! Endpoints:
//! - `GET /health` -> service liveness & hardware accelerator status (always unauthenticated)
//! - `GET /capabilities` -> host `FFmpeg` encoders, macOS Apple ML, and worker concurrency
//! - `POST /jobs` -> enqueue an async transcode/conversion job (returns `202 Accepted`)
//! - `GET /jobs` -> list queued, running, completed, and failed jobs
//! - `GET /jobs/<id>` -> inspect a specific job's live [`VideoProgress`] and output report
//! - `DELETE /jobs/<id>` -> remove a completed/failed job record from memory

use std::collections::BTreeMap;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result};
use export2_core::{
    Format, Operation, ProcessOptions, VideoProgress, ffmpeg_bin, ffprobe_bin, probe_capabilities,
    probe_video_accel, process_file_with_options_and_progress,
};
use serde_json::{Value, json};

static JOB_SEQ: AtomicU64 = AtomicU64::new(1);
const MAX_RETAINED_JOBS: usize = 1000;
const MAX_BODY_BYTES: usize = 4 * 1024 * 1024;
const MAX_HEADER_COUNT: usize = 64;
const MAX_HEADER_LINE_BYTES: usize = 8 * 1024;

struct CreateJobRequest {
    input: String,
    output: Option<String>,
    format: Option<String>,
    quality: Option<u8>,
    ops: Vec<Operation>,
    timeout_secs: Option<u64>,
    threads: Option<u32>,
    atomic_write: bool,
    webhook_url: Option<String>,
}

fn is_valid_webhook_url(url: &str) -> bool {
    let trimmed = url.trim();
    (trimmed.starts_with("http://") || trimmed.starts_with("https://"))
        && !trimmed.chars().any(char::is_whitespace)
}

fn parse_create_job(body: &[u8]) -> std::result::Result<CreateJobRequest, String> {
    let val: Value = serde_json::from_slice(body).map_err(|e| e.to_string())?;
    let input = val
        .get("input")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "missing non-empty `input` string".to_owned())?
        .to_owned();
    let ops = match val.get("ops") {
        None | Some(Value::Null) => Vec::new(),
        Some(v) => serde_json::from_value::<Vec<Operation>>(v.clone())
            .map_err(|e| format!("invalid `ops`: {e}"))?,
    };
    let webhook_url = val
        .get("webhook_url")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    if let Some(ref url) = webhook_url
        && !is_valid_webhook_url(url)
    {
        return Err("`webhook_url` must be an http:// or https:// URL without whitespace".to_owned());
    }
    Ok(CreateJobRequest {
        input,
        output: val
            .get("output")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned),
        format: val
            .get("format")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned),
        quality: val
            .get("quality")
            .and_then(Value::as_u64)
            .map(|q| q.clamp(1, 100) as u8),
        ops,
        timeout_secs: val.get("timeout_secs").and_then(Value::as_u64),
        threads: val
            .get("threads")
            .and_then(Value::as_u64)
            .map(|t| t.clamp(1, 64) as u32),
        atomic_write: val
            .get("atomic_write")
            .and_then(Value::as_bool)
            .unwrap_or(true),
        webhook_url,
    })
}

#[derive(Debug, Clone)]
struct JobRecord {
    id: String,
    seq: u64,
    status: String,
    input: String,
    output: String,
    progress: Option<VideoProgress>,
    input_bytes: Option<usize>,
    output_bytes: Option<usize>,
    applied_ops: Vec<String>,
    elapsed_ms: Option<u64>,
    error: Option<String>,
}

impl JobRecord {
    fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "status": self.status,
            "input": self.input,
            "output": self.output,
            "progress": self.progress,
            "inputBytes": self.input_bytes,
            "outputBytes": self.output_bytes,
            "appliedOps": self.applied_ops,
            "elapsedMs": self.elapsed_ms,
            "error": self.error,
        })
    }
}

struct QueuedJob {
    id: String,
    input: PathBuf,
    output: PathBuf,
    target_format: Option<Format>,
    quality: Option<u8>,
    ops: Vec<Operation>,
    options: ProcessOptions,
    webhook_url: Option<String>,
}

struct ServerState {
    jobs: Arc<Mutex<BTreeMap<String, JobRecord>>>,
    tx: Mutex<mpsc::Sender<QueuedJob>>,
    output_dir: PathBuf,
    workers: usize,
    api_key: Option<String>,
}

/// Starts the headless HTTP/1.1 job server and bounded background worker pool.
pub fn run_serve(
    host: &str,
    port: u16,
    workers: usize,
    output_dir: PathBuf,
    api_key: Option<String>,
) -> Result<()> {
    std::fs::create_dir_all(&output_dir)
        .with_context(|| format!("creating job output dir {}", output_dir.display()))?;
    let resolved_key = api_key
        .or_else(|| std::env::var("EXPORT2_API_KEY").ok())
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    let worker_count = workers.clamp(1, 32);
    let (tx, rx) = mpsc::channel::<QueuedJob>();
    let rx = Arc::new(Mutex::new(rx));
    let jobs = Arc::new(Mutex::new(BTreeMap::new()));
    let state = Arc::new(ServerState {
        jobs: Arc::clone(&jobs),
        tx: Mutex::new(tx),
        output_dir,
        workers: worker_count,
        api_key: resolved_key,
    });

    for _ in 0..worker_count {
        let rx_w = Arc::clone(&rx);
        let jobs_w = Arc::clone(&jobs);
        thread::spawn(move || worker_loop(&rx_w, &jobs_w));
    }

    let addr = format!("{host}:{port}");
    let listener =
        TcpListener::bind(&addr).with_context(|| format!("binding HTTP server on {addr}"))?;
    let bound_addr = listener.local_addr().map_or(addr, |a| a.to_string());
    let accel = probe_video_accel();
    println!(
        "Export² headless job server listening on http://{bound_addr} (workers: {worker_count}, backend: {}, auth: {})",
        accel.backend,
        if state.api_key.is_some() { "api-key" } else { "open" }
    );

    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let st = Arc::clone(&state);
        thread::spawn(move || {
            let _ = handle_connection(stream, &st);
        });
    }
    Ok(())
}

fn worker_loop(
    rx: &Arc<Mutex<mpsc::Receiver<QueuedJob>>>,
    jobs: &Arc<Mutex<BTreeMap<String, JobRecord>>>,
) {
    loop {
        let job = {
            let Ok(guard) = rx.lock() else { return };
            match guard.recv() {
                Ok(j) => j,
                Err(_) => return,
            }
        };

        if let Ok(mut map) = jobs.lock()
            && let Some(rec) = map.get_mut(&job.id)
        {
            "running".clone_into(&mut rec.status);
        }

        let job_id = job.id.clone();
        let jobs_cb = Arc::clone(jobs);
        let mut on_prog = move |p: VideoProgress| {
            if let Ok(mut map) = jobs_cb.lock()
                && let Some(rec) = map.get_mut(&job_id)
            {
                rec.progress = Some(p);
            }
        };

        let result = process_file_with_options_and_progress(
            &job.input,
            &job.output,
            &job.ops,
            job.target_format,
            job.quality,
            job.options,
            Some(&mut on_prog),
        );

        let snapshot = if let Ok(mut map) = jobs.lock() {
            if let Some(rec) = map.get_mut(&job.id) {
                match result {
                    Ok(res) => {
                        "completed".clone_into(&mut rec.status);
                        rec.input_bytes = Some(res.before.byte_size);
                        rec.output_bytes = Some(res.after.byte_size);
                        rec.applied_ops = res.applied_ops;
                        rec.elapsed_ms = Some(res.elapsed_ms);
                    }
                    Err(err) => {
                        "failed".clone_into(&mut rec.status);
                        rec.error = Some(err.to_string());
                    }
                }
                Some(rec.clone())
            } else {
                None
            }
        } else {
            None
        };

        if let (Some(url), Some(rec)) = (job.webhook_url.as_deref(), snapshot) {
            dispatch_webhook(url, &rec);
        }
    }
}

fn dispatch_webhook(url: &str, record: &JobRecord) {
    if !is_valid_webhook_url(url) {
        return;
    }
    let Ok(body) = serde_json::to_vec(&record.to_json()) else {
        return;
    };
    if let Ok(mut child) = Command::new("curl")
        .args([
            "-sS",
            "-X",
            "POST",
            "-H",
            "Content-Type: application/json",
            "--max-time",
            "15",
            "--data-binary",
            "@-",
            "--",
            url,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(&body);
        }
        let _ = child.wait();
    }
}

fn handle_connection(mut stream: TcpStream, state: &ServerState) -> Result<()> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(15)));
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut req_line = String::new();
    if reader.read_line(&mut req_line)? == 0 {
        return Ok(());
    }
    if req_line.len() > MAX_HEADER_LINE_BYTES {
        return write_json_response(
            &mut stream,
            "414 URI Too Long",
            &json!({ "error": "request line too long" }),
        );
    }
    let mut parts = req_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("/");

    let mut content_length = 0usize;
    let mut auth_token: Option<String> = None;
    let mut header_count = 0usize;
    loop {
        let mut hdr = String::new();
        let n = reader.read_line(&mut hdr)?;
        if n == 0 || hdr == "\r\n" || hdr == "\n" {
            break;
        }
        header_count += 1;
        if header_count > MAX_HEADER_COUNT || hdr.len() > MAX_HEADER_LINE_BYTES {
            return write_json_response(
                &mut stream,
                "431 Request Header Fields Too Large",
                &json!({ "error": "too many or oversized HTTP headers" }),
            );
        }
        if let Some((k, v)) = hdr.split_once(':') {
            let key = k.trim();
            let val = v.trim();
            if key.eq_ignore_ascii_case("content-length") {
                let Ok(parsed_len) = val.parse::<usize>() else {
                    return write_json_response(
                        &mut stream,
                        "400 Bad Request",
                        &json!({ "error": "invalid Content-Length header" }),
                    );
                };
                if parsed_len > MAX_BODY_BYTES {
                    return write_json_response(
                        &mut stream,
                        "413 Payload Too Large",
                        &json!({ "error": "request body exceeds 4 MiB limit" }),
                    );
                }
                content_length = parsed_len;
            } else if key.eq_ignore_ascii_case("authorization") {
                if val.len() >= 7 && val[..7].eq_ignore_ascii_case("bearer ") {
                    auth_token = Some(val[7..].trim().to_owned());
                }
            } else if key.eq_ignore_ascii_case("x-api-key") {
                auth_token = Some(val.to_owned());
            }
        }
    }

    let mut body = vec![0u8; content_length];
    if content_length > 0 {
        reader.read_exact(&mut body)?;
    }

    if method == "OPTIONS" {
        return write_empty_cors_response(&mut stream, "204 No Content");
    }

    let clean_path = path.split('?').next().unwrap_or(path);
    if clean_path != "/health"
        && let Some(ref expected) = state.api_key
        && auth_token.as_deref() != Some(expected.as_str())
    {
        return write_json_response(
            &mut stream,
            "401 Unauthorized",
            &json!({ "error": "missing or invalid API key" }),
        );
    }

    let (status, payload) = route_request(method, clean_path, &body, state);
    write_json_response(&mut stream, status, &payload)
}

fn route_request(method: &str, clean_path: &str, body: &[u8], state: &ServerState) -> (&'static str, Value) {
    match (method, clean_path) {
        ("GET", "/health") => {
            let accel = probe_video_accel();
            (
                "200 OK",
                json!({
                    "status": "ok",
                    "version": env!("CARGO_PKG_VERSION"),
                    "ffmpeg": accel.ffmpeg_available,
                    "backend": accel.backend,
                    "workers": state.workers,
                }),
            )
        }
        ("GET", "/capabilities") => (
            "200 OK",
            json!({
                "version": env!("CARGO_PKG_VERSION"),
                "workers": state.workers,
                "ffmpegPath": ffmpeg_bin(),
                "ffprobePath": ffprobe_bin(),
                "video": probe_video_accel(),
                "macos": probe_capabilities(),
            }),
        ),
        ("GET", "/jobs") => {
            let list: Vec<Value> = state
                .jobs
                .lock()
                .map(|m| m.values().map(JobRecord::to_json).collect())
                .unwrap_or_default();
            ("200 OK", json!({ "jobs": list }))
        }
        ("POST", "/jobs") => handle_create_job(body, state),
        ("GET", p) if p.starts_with("/jobs/") => {
            let id = p.strip_prefix("/jobs/").unwrap_or("");
            if id.is_empty() || id.contains('/') {
                return ("404 Not Found", json!({ "error": format!("job `{id}` not found") }));
            }
            let found = state
                .jobs
                .lock()
                .ok()
                .and_then(|m| m.get(id).map(JobRecord::to_json));
            match found {
                Some(val) => ("200 OK", val),
                None => ("404 Not Found", json!({ "error": format!("job `{id}` not found") })),
            }
        }
        ("DELETE", p) if p.starts_with("/jobs/") => {
            let id = p.strip_prefix("/jobs/").unwrap_or("");
            if id.is_empty() || id.contains('/') {
                return ("404 Not Found", json!({ "error": format!("job `{id}` not found") }));
            }
            let Ok(mut map) = state.jobs.lock() else {
                return (
                    "500 Internal Server Error",
                    json!({ "error": "job state lock poisoned" }),
                );
            };
            match map.get(id) {
                Some(rec) if rec.status == "queued" || rec.status == "running" => (
                    "409 Conflict",
                    json!({ "error": format!("job `{id}` is still {}; wait until finished before deleting", rec.status) }),
                ),
                Some(_) => {
                    map.remove(id);
                    ("200 OK", json!({ "deleted": id }))
                }
                None => ("404 Not Found", json!({ "error": format!("job `{id}` not found") })),
            }
        }
        _ => (
            "404 Not Found",
            json!({ "error": format!("unknown route `{method} {clean_path}`") }),
        ),
    }
}

fn handle_create_job(body: &[u8], state: &ServerState) -> (&'static str, Value) {
    let req = match parse_create_job(body) {
        Ok(r) => r,
        Err(err) => {
            return (
                "400 Bad Request",
                json!({ "error": format!("invalid job payload: {err}") }),
            );
        }
    };
    let target_format = match req.format.as_deref().map(str::parse::<Format>).transpose() {
        Ok(f) => f,
        Err(err) => {
            return (
                "400 Bad Request",
                json!({ "error": format!("invalid format: {err}") }),
            );
        }
    };

    let seq = JOB_SEQ.fetch_add(1, Ordering::Relaxed);
    let id = format!("job_{}_{seq}", std::process::id());
    let ext = target_format.map_or("mp4", Format::extension);
    let output = req
        .output
        .map_or_else(|| state.output_dir.join(format!("{id}.{ext}")), PathBuf::from);

    let record = JobRecord {
        id: id.clone(),
        seq,
        status: "queued".to_owned(),
        input: req.input.clone(),
        output: output.display().to_string(),
        progress: None,
        input_bytes: None,
        output_bytes: None,
        applied_ops: Vec::new(),
        elapsed_ms: None,
        error: None,
    };

    if let Ok(mut map) = state.jobs.lock() {
        if map.len() >= MAX_RETAINED_JOBS {
            // Evict oldest finished job so long-running servers have bounded memory
            if let Some(evict_id) = map
                .values()
                .filter(|r| r.status == "completed" || r.status == "failed")
                .min_by_key(|r| r.seq)
                .map(|r| r.id.clone())
            {
                map.remove(&evict_id);
            }
        }
        map.insert(id.clone(), record.clone());
    }

    let queued = QueuedJob {
        id: id.clone(),
        input: PathBuf::from(&req.input),
        output,
        target_format,
        quality: req.quality,
        ops: req.ops,
        options: ProcessOptions {
            allow_exec: false,
            max_jobs: None,
            skip_existing: false,
            atomic_write: req.atomic_write,
            timeout_secs: req.timeout_secs,
            video_threads: req.threads,
        },
        webhook_url: req.webhook_url,
    };

    if let Ok(tx) = state.tx.lock()
        && tx.send(queued).is_ok()
    {
        return ("202 Accepted", record.to_json());
    }

    (
        "503 Service Unavailable",
        json!({ "error": "job worker pool unavailable" }),
    )
}

fn write_empty_cors_response(stream: &mut TcpStream, status: &str) -> Result<()> {
    let header = format!(
        "HTTP/1.1 {status}\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Access-Control-Allow-Methods: GET, POST, DELETE, OPTIONS\r\n\
         Access-Control-Allow-Headers: Content-Type, Authorization, X-API-Key\r\n\
         Content-Length: 0\r\n\
         Connection: close\r\n\r\n"
    );
    stream.write_all(header.as_bytes())?;
    stream.flush()?;
    Ok(())
}

fn write_json_response(stream: &mut TcpStream, status: &str, payload: &Value) -> Result<()> {
    let body = serde_json::to_vec_pretty(payload)?;
    let header = format!(
        "HTTP/1.1 {status}\r\n\
         Content-Type: application/json\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Access-Control-Allow-Methods: GET, POST, DELETE, OPTIONS\r\n\
         Access-Control-Allow-Headers: Content-Type, Authorization, X-API-Key\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes())?;
    stream.write_all(&body)?;
    stream.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn webhook_url_validator_blocks_non_http_and_whitespace() {
        assert!(is_valid_webhook_url("https://hooks.example.com/export2"));
        assert!(is_valid_webhook_url("http://127.0.0.1:9000/callback"));
        assert!(!is_valid_webhook_url("file:///etc/passwd"));
        assert!(!is_valid_webhook_url("ftp://example.com/x"));
        assert!(!is_valid_webhook_url("-o /tmp/pwn https://example.com"));
        assert!(!is_valid_webhook_url("https://example.com/a b"));
    }

    #[test]
    fn serve_router_and_worker_execute_job_lifecycle_and_delete() {
        let tmp = std::env::temp_dir().join(format!("export2-serve-unit-{}", std::process::id()));
        let jobs_dir = tmp.join("jobs");
        let _ = std::fs::create_dir_all(&jobs_dir);
        let svg_path = tmp.join("icon.svg");
        let png_path = tmp.join("icon.png");
        let _ = std::fs::write(
            &svg_path,
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24"><rect width="24" height="24" fill="#e11d48"/></svg>"##,
        );

        let (tx, rx) = mpsc::channel::<QueuedJob>();
        let rx = Arc::new(Mutex::new(rx));
        let jobs = Arc::new(Mutex::new(BTreeMap::new()));
        let state = Arc::new(ServerState {
            jobs: Arc::clone(&jobs),
            tx: Mutex::new(tx),
            output_dir: jobs_dir,
            workers: 1,
            api_key: Some("k".to_owned()),
        });
        let rx_w = Arc::clone(&rx);
        let jobs_w = Arc::clone(&jobs);
        let handle = thread::spawn(move || worker_loop(&rx_w, &jobs_w));

        let (st_h, health) = route_request("GET", "/health", b"", &state);
        assert_eq!(st_h, "200 OK");
        assert_eq!(health["status"], "ok");

        // Reject invalid webhook_url
        let bad_body = serde_json::to_vec(&json!({
            "input": svg_path.to_string_lossy(),
            "webhook_url": "file:///etc/passwd"
        }))
        .unwrap_or_default();
        let (st_bad, _) = route_request("POST", "/jobs", &bad_body, &state);
        assert_eq!(st_bad, "400 Bad Request");

        // Enqueue valid conversion job
        let ok_body = serde_json::to_vec(&json!({
            "input": svg_path.to_string_lossy(),
            "output": png_path.to_string_lossy(),
            "format": "png",
            "ops": [{ "op": "recolor", "from": "#e11d48", "to": "#1d4ed8", "tolerance": 0.25 }]
        }))
        .unwrap_or_default();
        let (st_new, created) = route_request("POST", "/jobs", &ok_body, &state);
        assert_eq!(st_new, "202 Accepted");
        let job_id = created["id"].as_str().unwrap_or_default().to_owned();

        let started = Instant::now();
        loop {
            let (st_get, rec) = route_request("GET", &format!("/jobs/{job_id}"), b"", &state);
            assert_eq!(st_get, "200 OK");
            if rec["status"] == "completed" {
                assert!(rec["outputBytes"].as_u64().unwrap_or(0) > 40);
                break;
            }
            assert_ne!(rec["status"], "failed", "job failed: {rec}");
            assert!(started.elapsed() < Duration::from_secs(10));
            thread::sleep(Duration::from_millis(20));
        }
        assert!(png_path.exists());

        // Reject nested/duplicate prefix paths and empty IDs cleanly
        let (st_dup, _) = route_request("GET", &format!("/jobs//jobs/{job_id}"), b"", &state);
        assert_eq!(st_dup, "404 Not Found");
        let (st_empty, _) = route_request("GET", "/jobs/", b"", &state);
        assert_eq!(st_empty, "404 Not Found");

        // Blank output & format strings fall back to None instead of empty PathBuf
        let parsed_blank = parse_create_job(br#"{"input":"a.svg","output":"   ","format":""}"#);
        assert!(matches!(
            parsed_blank,
            Ok(ref r) if r.output.is_none() && r.format.is_none()
        ));

        // Delete job record
        let (st_del, _) = route_request("DELETE", &format!("/jobs/{job_id}"), b"", &state);
        assert_eq!(st_del, "200 OK");
        let (st_missing, _) = route_request("GET", &format!("/jobs/{job_id}"), b"", &state);
        assert_eq!(st_missing, "404 Not Found");

        drop(state);
        let _ = handle.join();
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn delete_rejects_active_queued_or_running_jobs_with_conflict() {
        let (tx, _rx) = mpsc::channel::<QueuedJob>();
        let jobs = Arc::new(Mutex::new(BTreeMap::new()));
        if let Ok(mut m) = jobs.lock() {
            m.insert(
                "job_active".to_owned(),
                JobRecord {
                    id: "job_active".to_owned(),
                    seq: 1,
                    status: "running".to_owned(),
                    input: "a.mp4".to_owned(),
                    output: "b.mp4".to_owned(),
                    progress: None,
                    input_bytes: None,
                    output_bytes: None,
                    applied_ops: Vec::new(),
                    elapsed_ms: None,
                    error: None,
                },
            );
        }
        let state = ServerState {
            jobs,
            tx: Mutex::new(tx),
            output_dir: PathBuf::from("/tmp"),
            workers: 1,
            api_key: None,
        };
        let (st, _) = route_request("DELETE", "/jobs/job_active", b"", &state);
        assert_eq!(st, "409 Conflict");
    }
}
