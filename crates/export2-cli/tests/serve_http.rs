//! End-to-end HTTP integration test for `export2 serve`.
#![expect(clippy::expect_used, reason = "integration tests assert via expect")]

use std::fmt::Write as _;
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::TcpStream;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

fn http_request(
    port: u16,
    method: &str,
    path: &str,
    auth: Option<&str>,
    body: Option<&str>,
) -> (u16, String, String) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect server");
    let body_bytes = body.unwrap_or("").as_bytes();
    let mut req = format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n");
    if let Some(tok) = auth {
        let _ = write!(req, "Authorization: Bearer {tok}\r\n");
    }
    if !body_bytes.is_empty() {
        req.push_str("Content-Type: application/json\r\n");
    }
    let _ = write!(
        req,
        "Content-Length: {}\r\nConnection: close\r\n\r\n",
        body_bytes.len()
    );
    stream.write_all(req.as_bytes()).expect("write headers");
    if !body_bytes.is_empty() {
        stream.write_all(body_bytes).expect("write body");
    }
    let mut resp = String::new();
    stream.read_to_string(&mut resp).expect("read response");
    let (head, body_out) = resp.split_once("\r\n\r\n").unwrap_or((&resp, ""));
    let code = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|c| c.parse::<u16>().ok())
        .unwrap_or(0);
    (code, head.to_owned(), body_out.to_owned())
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "end-to-end HTTP test exercises health, CORS, auth, webhook validation, job lifecycle, and delete"
)]
fn serve_http_health_auth_cors_job_lifecycle_and_webhook_validation() {
    let tmp = std::env::temp_dir().join(format!("export2-serve-test-{}", std::process::id()));
    let jobs_dir = tmp.join("jobs");
    std::fs::create_dir_all(&jobs_dir).expect("mkdir tmp");
    let svg_path = tmp.join("badge.svg");
    let png_path = tmp.join("badge.png");
    std::fs::write(
        &svg_path,
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"><rect width="32" height="32" fill="#e11d48"/></svg>"##,
    )
    .expect("write svg");

    let bin = env!("CARGO_BIN_EXE_export2");
    let mut child = Command::new(bin)
        .args([
            "serve",
            "--host",
            "127.0.0.1",
            "--port",
            "0",
            "--workers",
            "2",
            "--output-dir",
            jobs_dir.to_string_lossy().as_ref(),
            "--api-key",
            "secret-key",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn export2 serve");

    let stdout = child.stdout.take().expect("child stdout");
    let mut reader = BufReader::new(stdout);
    let mut banner = String::new();
    reader.read_line(&mut banner).expect("read server banner");
    let port: u16 = banner
        .split("http://127.0.0.1:")
        .nth(1)
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|p| p.parse::<u16>().ok())
        .expect("parse bound port from banner");

    // In network-isolated sandboxes that deny loopback connect(2), skip live socket assertions cleanly
    if let Err(err) = TcpStream::connect(("127.0.0.1", port))
        && err.kind() == ErrorKind::PermissionDenied
    {
        let _ = child.kill();
        let _ = child.wait();
        let _ = std::fs::remove_dir_all(&tmp);
        return;
    }

    // 1. /health is unauthenticated and returns CORS headers
    let (code, head, body) = http_request(port, "GET", "/health", None, None);
    assert_eq!(code, 200);
    assert!(head.contains("Access-Control-Allow-Origin: *"));
    let health: Value = serde_json::from_str(&body).expect("parse health");
    assert_eq!(health["status"], "ok");

    // 2. OPTIONS CORS preflight succeeds
    let (code, _, _) = http_request(port, "OPTIONS", "/jobs", None, None);
    assert_eq!(code, 204);

    // 3. Protected routes reject missing/wrong API key
    let (code, _, _) = http_request(port, "GET", "/capabilities", None, None);
    assert_eq!(code, 401);
    let (code, _, _) = http_request(port, "GET", "/capabilities", Some("secret-key"), None);
    assert_eq!(code, 200);

    // 4. Rejects non-HTTP webhook_url (security guard against file:// injection)
    let bad_payload = json!({
        "input": svg_path.to_string_lossy(),
        "output": png_path.to_string_lossy(),
        "webhook_url": "file:///etc/passwd"
    })
    .to_string();
    let (code, _, _) = http_request(port, "POST", "/jobs", Some("secret-key"), Some(&bad_payload));
    assert_eq!(code, 400);

    // 5. Enqueue real conversion job & poll to completion
    let payload = json!({
        "input": svg_path.to_string_lossy(),
        "output": png_path.to_string_lossy(),
        "format": "png",
        "ops": [{ "op": "recolor", "from": "#e11d48", "to": "#1d4ed8", "tolerance": 0.25 }]
    })
    .to_string();
    let (code, _, body) = http_request(port, "POST", "/jobs", Some("secret-key"), Some(&payload));
    assert_eq!(code, 202);
    let created: Value = serde_json::from_str(&body).expect("parse created job");
    let job_id = created["id"].as_str().expect("job id").to_owned();

    let poll_start = Instant::now();
    loop {
        let (code, _, body) =
            http_request(port, "GET", &format!("/jobs/{job_id}"), Some("secret-key"), None);
        assert_eq!(code, 200);
        let status_json: Value = serde_json::from_str(&body).expect("parse status");
        if status_json["status"] == "completed" {
            assert!(status_json["outputBytes"].as_u64().unwrap_or(0) > 50);
            break;
        }
        assert_ne!(status_json["status"], "failed", "job failed: {status_json}");
        assert!(poll_start.elapsed() < Duration::from_secs(10), "job timed out");
        thread::sleep(Duration::from_millis(40));
    }
    assert!(png_path.exists());

    // 6. DELETE /jobs/:id removes record cleanly
    let (code, _, _) =
        http_request(port, "DELETE", &format!("/jobs/{job_id}"), Some("secret-key"), None);
    assert_eq!(code, 200);
    let (code, _, _) =
        http_request(port, "GET", &format!("/jobs/{job_id}"), Some("secret-key"), None);
    assert_eq!(code, 404);

    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_dir_all(&tmp);
}
