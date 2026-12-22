//! A large upload held on disk, on both servers. A route declared
//! `@upload(max_mb: 8, ..., disk_over_mb: 1)` holds a file past 1 MB in a
//! private file under the data directory instead of memory, by the one
//! reader both servers call (`corvid_runtime::upload_reading`) and the
//! one set of rules for the directory (`corvid_runtime::held_upload`).
//!
//! The same program runs under `corvid serve` and as a built server, and
//! both give the same answers. `size()`, `bytes()` and `text()` read the
//! same values from a held file as from memory, a file over the limit is
//! refused alike, and a trace records the held file's SHA-256 and never
//! its content. No held file is left behind once a request has ended. A
//! server whose directory for held uploads cannot be made refuses to
//! start, naming why, on both.

mod serve_support;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

/// Three routes with the same upload policy: one reads only the size, one
/// the bytes and one the text.
fn program() -> String {
    let route = |path: &str, body: &str| {
        format!("    @upload(max_mb: 8, mime: \"text/plain\", disk_over_mb: 1)\n    route POST \"{path}\" body Upload<Text> -> json Receipt:\n        {body}\n")
    };
    let mut source = "traces:\n    location: env(\"CORVID_TEST_TRACE_DIR\")\n    keep: 720 hours\n\ntype Receipt:\n    size: Int\n    digest: String\n\nserver files:\n".to_string();
    source.push_str(&route("/size", "return Receipt(body.size(), \"\")"));
    source.push_str(&route("/digest", "return Receipt(body.bytes().length(), body.bytes().sha256().to_hex())"));
    source.push_str(&route("/text", "return Receipt(body.text().length(), body.text().utf8().sha256().to_hex())"));
    source
}

const BOUNDARY: &str = "----corvidboundaryHeldOnDisk";

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The file's content: printable text, so `text()` reads it whole.
fn content(len: usize) -> Vec<u8> {
    (0..len).map(|i| b'a' + (i % 26) as u8).collect()
}

/// The status and body of `POST path` with one file part holding `file`.
fn post(port: u16, path: &str, file: &[u8]) -> (u16, serde_json::Value) {
    let mut body = format!("--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"big.txt\"\r\nContent-Type: text/plain\r\n\r\n").into_bytes();
    body.extend_from_slice(file);
    body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
    let head = format!(
        "POST {path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: multipart/form-data; boundary={BOUNDARY}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes()).and_then(|()| stream.write_all(&body));
    let mut raw = Vec::new();
    let _ = stream.read_to_end(&mut raw);
    let text = String::from_utf8_lossy(&raw).into_owned();
    let status = text.split_whitespace().nth(1).and_then(|status| status.parse().ok()).unwrap_or(0);
    let body = text.split("\r\n\r\n").nth(1).unwrap_or("");
    (status, serde_json::from_str(body).unwrap_or_else(|_| serde_json::Value::String(body.to_string())))
}

/// The requests both servers are held to, in order.
fn the_requests(port: u16) -> Vec<(u16, serde_json::Value)> {
    let held = content(3 * 1024 * 1024);
    let small = content(100);
    vec![
        post(port, "/size", &held),
        post(port, "/digest", &held),
        post(port, "/text", &held),
        post(port, "/digest", &small),
        post(port, "/size", &content(9 * 1024 * 1024)),
    ]
}

/// Every file under `uploads` but a directory's lock: what a server still
/// holds there.
fn held_files(uploads: &Path) -> Vec<std::path::PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![uploads.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else if path.file_name().is_some_and(|name| name != ".lock") {
                found.push(path);
            }
        }
    }
    found
}

/// Every upload the traces in `runs` record, sorted, and their whole text.
fn recorded_uploads(runs: &Path) -> (Vec<serde_json::Value>, String) {
    let mut text = String::new();
    let mut uploads = Vec::new();
    for entry in std::fs::read_dir(runs).unwrap().flatten() {
        let Ok(trace) = std::fs::read_to_string(entry.path()) else { continue };
        for line in trace.lines() {
            let Ok(event) = serde_json::from_str::<serde_json::Value>(line) else { continue };
            if event["kind"] == "run_started" {
                uploads.extend(event["args"].as_array().into_iter().flatten().filter(|arg| arg.get("sha256").is_some()).cloned());
            }
        }
        text.push_str(&trace);
    }
    uploads.sort_by_key(|upload| upload.to_string());
    (uploads, text)
}

#[test]
fn both_servers_hold_a_large_upload_on_disk_and_read_it_alike() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), program()).unwrap();
    let (serve_data, built_data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (serve_runs, built_runs) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());

    let mut serve = Command::new(env!("CARGO_BIN_EXE_corvid"));
    serve
        .args(["serve", "main.cor", "--listen", "127.0.0.1:0"])
        .env("CORVID_SERVE_DATA_DIR", serve_data.path())
        .env("CORVID_TEST_TRACE_DIR", serve_runs.path())
        .current_dir(dir.path())
        .stderr(Stdio::inherit());
    let (child, port) = serve_support::serve_on_its_own_port(&mut serve);
    let served = Running(child);
    let from_serve = the_requests(port);
    let serve_left = held_files(&serve_data.path().join("uploads"));
    drop(served);

    let mut built = serve_support::built_server(dir.path());
    built.env("CORVID_SERVE_DATA_DIR", built_data.path()).env("CORVID_TEST_TRACE_DIR", built_runs.path()).stderr(Stdio::inherit());
    let (child, port) = serve_support::serve_on_its_own_port(&mut built);
    let server = Running(child);
    let from_built = the_requests(port);
    let built_left = held_files(&built_data.path().join("uploads"));
    drop(server);

    let held = content(3 * 1024 * 1024);
    let digest = corvid_crypto::sha256(&corvid_crypto::Bytes::new(&held)).to_hex();
    let small_digest = corvid_crypto::sha256(&corvid_crypto::Bytes::new(&content(100))).to_hex();
    let size = held.len();
    assert_eq!(from_serve[0], (200, serde_json::json!({ "size": size, "digest": "" })));
    assert_eq!(from_serve[1], (200, serde_json::json!({ "size": size, "digest": digest })), "bytes() reads the held file");
    assert_eq!(from_serve[2], (200, serde_json::json!({ "size": size, "digest": digest })), "text() reads the held file");
    assert_eq!(from_serve[3], (200, serde_json::json!({ "size": 100, "digest": small_digest })), "a small file stays in memory");
    assert_eq!((from_serve[4].0, &from_serve[4].1["error"]), (400, &serde_json::json!("upload_too_large")), "{:?}", from_serve[4]);
    assert_eq!(from_built, from_serve, "the built server answers each request as corvid serve does");

    assert!(serve_left.is_empty(), "corvid serve left held files: {serve_left:?}");
    assert!(built_left.is_empty(), "the built server left held files: {built_left:?}");

    // Each trace records the held file's digest, the same on both servers,
    // and never its content.
    let (served_uploads, served_text) = recorded_uploads(serve_runs.path());
    let (built_uploads, built_text) = recorded_uploads(built_runs.path());
    assert!(served_uploads.iter().filter(|upload| upload["sha256"] == serde_json::json!(digest)).count() >= 3, "{served_uploads:?}");
    assert_eq!(built_uploads, served_uploads, "both servers record the same uploads");
    let sample = String::from_utf8(content(64)).unwrap();
    for (server, text) in [("corvid serve", &served_text), ("the built server", &built_text)] {
        assert!(!text.contains(&sample), "{server}'s trace holds the file's content");
    }
}

#[test]
fn a_server_that_cannot_hold_uploads_on_disk_refuses_to_start_on_both() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), program()).unwrap();
    // `uploads` under the data directory is a file, so no directory can be
    // made there.
    let data = tempfile::tempdir().unwrap();
    std::fs::write(data.path().join("uploads"), "not a directory").unwrap();
    let traces = tempfile::tempdir().unwrap();

    let serve = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(["serve", "main.cor", "--listen", "127.0.0.1:0"])
        .env("CORVID_SERVE_DATA_DIR", data.path())
        .env("CORVID_TEST_TRACE_DIR", traces.path())
        .current_dir(dir.path())
        .output()
        .unwrap();
    let mut built = serve_support::built_server(dir.path());
    let built = built.env("CORVID_SERVE_DATA_DIR", data.path()).env("CORVID_TEST_TRACE_DIR", traces.path()).output().unwrap();
    for (server, out) in [("corvid serve", &serve), ("the built server", &built)] {
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success(), "{server} started: {said}");
        assert!(said.contains("holds large uploads on disk (`disk_over_mb`), but"), "{server}: {said}");
    }
}
