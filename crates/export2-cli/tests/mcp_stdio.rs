//! End-to-end stdio JSON-RPC integration tests for `export2 mcp`.
#![expect(clippy::expect_used, reason = "integration tests assert via expect")]

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

use serde_json::{Value, json};

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "end-to-end stdio session tests initialize, list, inspect, convert, and diff sequentially"
)]
fn mcp_stdio_initialize_list_inspect_and_convert() {
    let bin = env!("CARGO_BIN_EXE_export2");
    let mut child = Command::new(bin)
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn export2 mcp");

    let mut stdin = child.stdin.take().expect("child stdin");
    let stdout = child.stdout.take().expect("child stdout");
    let mut reader = BufReader::new(stdout);

    let mut send = |msg: &Value| -> Value {
        let line = serde_json::to_string(msg).expect("serialize request");
        writeln!(stdin, "{line}").expect("write request");
        stdin.flush().expect("flush");
        let mut resp_line = String::new();
        reader.read_line(&mut resp_line).expect("read response");
        serde_json::from_str(&resp_line).expect("parse response json")
    };

    // 1. initialize
    let init = send(&json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": { "protocolVersion": "2024-11-05" }
    }));
    assert_eq!(init["result"]["serverInfo"]["name"], "export2");

    // 2. tools/list
    let tools = send(&json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/list"
    }));
    let list = tools["result"]["tools"].as_array().expect("tools array");
    assert_eq!(list.len(), 55);

    // 2b. video_accel_probe over MCP
    let probe = send(&json!({
        "jsonrpc": "2.0",
        "id": 22,
        "method": "tools/call",
        "params": { "name": "video_accel_probe", "arguments": {} }
    }));
    assert_eq!(probe["result"]["isError"], false);
    assert!(probe["result"]["structuredContent"]["backend"].is_string());

    // 3. list_formats
    let fmts = send(&json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "tools/call",
        "params": { "name": "list_formats", "arguments": {} }
    }));
    assert_eq!(fmts["result"]["isError"], false);
    let format_names: Vec<&str> = fmts["result"]["structuredContent"]["formats"]
        .as_array()
        .expect("formats")
        .iter()
        .filter_map(|v| v["format"].as_str())
        .collect();
    assert!(format_names.contains(&"ico"));
    assert!(format_names.contains(&"obj"));
    assert!(format_names.contains(&"stl"));
    assert!(format_names.contains(&"fasta"));
    assert!(format_names.contains(&"pdb"));
    assert!(format_names.contains(&"dxf"));
    assert!(format_names.contains(&"gerber"));
    assert!(format_names.contains(&"kicad-pcb"));
    assert!(format_names.contains(&"zip"));
    assert!(format_names.contains(&"tar.gz"));
    assert!(format_names.contains(&"deb"));
    assert!(format_names.contains(&"whl"));
    assert!(format_names.contains(&"jar"));
    assert!(format_names.contains(&"eml"));
    assert!(format_names.contains(&"mbox"));
    assert!(format_names.contains(&"har"));
    assert!(format_names.contains(&"warc"));
    assert!(format_names.contains(&"rss"));
    assert!(format_names.contains(&"atom"));
    assert!(format_names.contains(&"jsonfeed"));
    assert!(format_names.contains(&"opml"));
    assert!(format_names.contains(&"mhtml"));
    assert!(format_names.contains(&"syslog"));
    assert!(format_names.contains(&"cef"));
    assert!(format_names.contains(&"leef"));
    assert!(format_names.contains(&"clf"));
    assert!(format_names.contains(&"logfmt"));
    assert!(format_names.contains(&"pem"));
    assert!(format_names.contains(&"der"));
    assert!(format_names.contains(&"csr"));
    assert!(format_names.contains(&"jwk"));
    assert!(format_names.contains(&"jwks"));
    assert!(format_names.contains(&"jwt"));
    assert!(format_names.contains(&"sshkey"));
    assert!(format_names.contains(&"pgp"));
    assert!(format_names.contains(&"sbom"));
    assert!(format_names.contains(&"pcap"));
    assert!(format_names.contains(&"pcapng"));
    assert!(format_names.contains(&"zone"));
    assert!(format_names.contains(&"hosts"));
    assert!(format_names.contains(&"netflow"));
    assert!(format_names.contains(&"zeek"));
    assert!(format_names.contains(&"dicom"));
    assert!(format_names.contains(&"hl7"));
    assert!(format_names.contains(&"fhirjson"));
    assert!(format_names.contains(&"fhirndjson"));
    assert!(format_names.contains(&"cda"));
    assert!(format_names.contains(&"edf"));
    assert!(format_names.contains(&"nifti"));
    assert!(format_names.contains(&"wfdb"));
    assert!(format_names.contains(&"astm"));
    assert!(format_names.contains(&"iptables"));
    assert!(format_names.contains(&"haproxy"));
    assert!(format_names.contains(&"nginx"));
    assert!(format_names.contains(&"otlp"));
    assert!(format_names.contains(&"ctrace"));
    assert!(format_names.contains(&"folded"));
    assert!(format_names.contains(&"prom"));
    assert!(format_names.contains(&"dockerfile"));
    assert!(format_names.contains(&"compose"));
    assert!(format_names.contains(&"k8s"));
    assert!(format_names.contains(&"tf"));
    assert!(format_names.contains(&"openapi"));
    assert!(format_names.contains(&"graphql"));
    assert!(format_names.contains(&"proto"));
    assert!(format_names.contains(&"gha"));
    assert!(format_names.contains(&"helm"));
    assert!(format_names.contains(&"ofx"));
    assert!(format_names.contains(&"qif"));
    assert!(format_names.contains(&"mt940"));
    assert!(format_names.contains(&"camt053"));
    assert!(format_names.contains(&"pain001"));
    assert!(format_names.contains(&"ach"));
    assert!(format_names.contains(&"beancount"));
    assert!(format_names.contains(&"ledger"));
    assert!(format_names.contains(&"xbrl"));
    assert!(format_names.contains(&"bib"));
    assert!(format_names.contains(&"ris"));
    assert!(format_names.contains(&"csljson"));
    assert!(format_names.contains(&"enw"));
    assert!(format_names.contains(&"tex"));
    assert!(format_names.contains(&"org"));
    assert!(format_names.contains(&"ttl"));
    assert!(format_names.contains(&"jsonld"));
    assert!(format_names.contains(&"graphml"));
    assert!(format_names.contains(&"gguf"));
    assert!(format_names.contains(&"safetensors"));
    assert!(format_names.contains(&"onnx"));
    assert!(format_names.contains(&"npy"));
    assert!(format_names.contains(&"hftok"));
    assert!(format_names.contains(&"chatjsonl"));
    assert!(format_names.contains(&"modelcard"));
    assert!(format_names.contains(&"mleval"));
    assert!(format_names.contains(&"peft"));
    assert!(format_names.contains(&"dicom"));
    assert!(format_names.contains(&"hl7"));
    assert!(format_names.contains(&"fhirjson"));
    assert!(format_names.contains(&"vox"));
    assert!(format_names.contains(&"bvh"));
    assert!(format_names.contains(&"tmx"));
    assert!(format_names.contains(&"ldtk"));
    assert!(format_names.contains(&"aseprite"));
    assert!(format_names.contains(&"bmfont"));
    assert!(format_names.contains(&"atlas"));
    assert!(format_names.contains(&"mtl"));
    assert!(format_names.contains(&"yarn"));
    assert!(format_names.contains(&"dbc"));
    assert!(format_names.contains(&"canasc"));
    assert!(format_names.contains(&"candump"));
    assert!(format_names.contains(&"mcap"));
    assert!(format_names.contains(&"urdf"));
    assert!(format_names.contains(&"gsdf"));
    assert!(format_names.contains(&"nmea"));
    assert!(format_names.contains(&"influxlp"));
    assert!(format_names.contains(&"waypoints"));

    // 4. inspect_file + convert_file (SVG -> ICO + recolor)
    let tmp = std::env::temp_dir().join(format!("export2-mcp-test-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).expect("create temp dir");
    let svg_path = tmp.join("logo.svg");
    let ico_path = tmp.join("logo.ico");
    std::fs::write(
        &svg_path,
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 64 64"><rect width="64" height="64" fill="#ff0000"/></svg>"##,
    )
    .expect("write svg");

    let insp = send(&json!({
        "jsonrpc": "2.0",
        "id": 4,
        "method": "tools/call",
        "params": { "name": "inspect_file", "arguments": { "path": svg_path.to_string_lossy() } }
    }));
    assert_eq!(insp["result"]["isError"], false);
    assert_eq!(insp["result"]["structuredContent"]["format"], "svg");

    let conv = send(&json!({
        "jsonrpc": "2.0",
        "id": 5,
        "method": "tools/call",
        "params": {
            "name": "convert_file",
            "arguments": {
                "input": svg_path.to_string_lossy(),
                "output": ico_path.to_string_lossy(),
                "ops": [{ "op": "recolor", "from": "#ff0000", "to": "#1d4ed8", "tolerance": 0.2 }]
            }
        }
    }));
    assert_eq!(conv["result"]["isError"], false);
    assert_eq!(conv["result"]["structuredContent"]["output_format"], "ico");
    assert!(ico_path.exists());

    // 5. check_assets via MCP
    let checked = send(&json!({
        "jsonrpc": "2.0",
        "id": 6,
        "method": "tools/call",
        "params": {
            "name": "check_assets",
            "arguments": {
                "input": svg_path.to_string_lossy(),
                "max_width": 128
            }
        }
    }));
    assert_eq!(checked["result"]["isError"], false);
    assert_eq!(checked["result"]["structuredContent"]["passed_files"], 1);

    // 6. diff_assets via MCP
    let diffed = send(&json!({
        "jsonrpc": "2.0",
        "id": 7,
        "method": "tools/call",
        "params": {
            "name": "diff_assets",
            "arguments": {
                "before": svg_path.to_string_lossy(),
                "after": ico_path.to_string_lossy()
            }
        }
    }));
    assert_eq!(diffed["result"]["isError"], false);
    assert!(
        diffed["result"]["structuredContent"]["changed_pixel_pct"]
            .as_f64()
            .expect("pct")
            > 50.0
    );

    drop(stdin);
    let status = child.wait().expect("wait child");
    assert!(status.success());
    let _ = std::fs::remove_dir_all(&tmp);
}
