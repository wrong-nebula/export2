//! Zero-dependency headless HTTP/1.1 media job server (`export2 serve`).
//!
//! Endpoints:
//! - `GET /health` -> service liveness & hardware accelerator status
//! - `GET /capabilities` -> host `FFmpeg` encoders, macOS Apple ML, and worker concurrency
//! - `POST /jobs` -> enqueue an async transcode/conversion job (returns `202 Accepted`)
//! - `GET /jobs` -> list queued, running, completed, and failed jobs
//! - `GET /jobs/<id>` -> inspect a specific job's live [`VideoProgress`] and output report

use std::collections::BTreeMap;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;

use anyhow::{Context, Result};
use export2_core::{
    Format, Operation, ProcessOptions, VideoProgress, ffmpeg_bin, ffprobe_bin, probe_capabilities,
    probe_video_accel, process_file_with_options_and_progress,
};
use serde_json::{Value, json};

static JOB_SEQ: AtomicU64 = AtomicU64::new(1);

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
    Ok(CreateJobRequest {
        input,
        output: val.get("output").and_then(Value::as_str).map(str::to_owned),
        format: val.get("format").and_then(Value::as_str).map(str::to_owned),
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
        webhook_url: val
            .get("webhook_url")
            .and_then(Value::as_str)
            .map(str::to_owned),
    })
}

#[derive(Debug, Clone)]
struct JobRecord {
    id: String,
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
    jobs: Mutex<BTreeMap<String, JobRecord>>,
    tx: Mutex<mpsc::Sender<QueuedJob>>,
    output_dir: PathBuf,
    workers: usize,
}

/// Starts the headless HTTP/1.1 job server and bounded background worker pool.
pub fn run_serve(host: &str, port: u16, workers: usize, output_dir: PathBuf) -> Result<()> {
    std::fs::create_dir_all(&output_dir)
        .with_context(|| format!("creating job output dir {}", output_dir.display()))?;
    let worker_count = workers.clamp(1, 32);
    let (tx, rx) = mpsc::channel::<QueuedJob>();
    let rx = Arc::new(Mutex::new(rx));
    let state = Arc::new(ServerState {
        jobs: Mutex::new(BTreeMap::new()),
        tx: Mutex::new(tx),
        output_dir,
        workers: worker_count,
    });

    for _ in 0..worker_count {
        let rx_w = Arc::clone(&rx);
        let state_w = Arc::clone(&state);
        thread::spawn(move || worker_loop(&rx_w, &state_w));
    }

    let addr = format!("{host}:{port}");
    let listener =
        TcpListener::bind(&addr).with_context(|| format!("binding HTTP server on {addr}"))?;
    let accel = probe_video_accel();
    println!(
        "Export² headless job server listening on http://{addr} (workers: {worker_count}, backend: {})",
        accel.backend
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

fn worker_loop(rx: &Arc<Mutex<mpsc::Receiver<QueuedJob>>>, state: &Arc<ServerState>) {
    loop {
        let job = {
            let Ok(guard) = rx.lock() else { return };
            match guard.recv() {
                Ok(j) => j,
                Err(_) => return,
            }
        };

        if let Ok(mut map) = state.jobs.lock()
            && let Some(rec) = map.get_mut(&job.id)
        {
            "running".clone_into(&mut rec.status);
        }

        let job_id = job.id.clone();
        let state_cb = Arc::clone(state);
        let mut on_prog = move |p: VideoProgress| {
            if let Ok(mut map) = state_cb.jobs.lock()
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

        let snapshot = if let Ok(mut map) = state.jobs.lock() {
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
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut req_line = String::new();
    if reader.read_line(&mut req_line)? == 0 {
        return Ok(());
    }
    let mut parts = req_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("/");

    let mut content_length = 0usize;
    loop {
        let mut hdr = String::new();
        let n = reader.read_line(&mut hdr)?;
        if n == 0 || hdr == "\r\n" || hdr == "\n" {
            break;
        }
        if let Some((k, v)) = hdr.split_once(':')
            && k.trim().eq_ignore_ascii_case("content-length")
        {
            content_length = v.trim().parse::<usize>().unwrap_or(0).min(4 * 1024 * 1024);
        }
    }

    let mut body = vec![0u8; content_length];
    if content_length > 0 {
        reader.read_exact(&mut body)?;
    }

    let (status, payload) = route_request(method, path, &body, state);
    write_json_response(&mut stream, status, &payload)
}

fn route_request(method: &str, path: &str, body: &[u8], state: &ServerState) -> (&'static str, Value) {
    let clean_path = path.split('?').next().unwrap_or(path);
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
            let id = p.trim_start_matches("/jobs/");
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

fn write_json_response(stream: &mut TcpStream, status: &str, payload: &Value) -> Result<()> {
    let body = serde_json::to_vec_pretty(payload)?;
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes())?;
    stream.write_all(&body)?;
    stream.flush()?;
    Ok(())
}
