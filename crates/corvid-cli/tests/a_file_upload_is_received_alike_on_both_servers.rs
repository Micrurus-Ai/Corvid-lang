//! A route that takes `body Upload<Format>` on both servers: `corvid
//! serve` and the server `corvid build --target server` makes read the
//! upload with one reader (`corvid_runtime::upload_reading`), so they take
//! the same file, give the handler the same name, media type, size, bytes
//! and text, and refuse the same requests with the same status and words.

mod serve_support;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

const PROGRAM: &str = r#"traces:
    location: env("CORVID_TEST_TRACE_DIR")
    keep: 720 hours

type Receipt:
    name: String
    kind: String
    size: Int
    length: Int
    text_digest: String

server notes:
    @upload(max_bytes: 24, mime: "text/plain")
    route POST "/notes" body Upload<Text> -> json Receipt:
        return Receipt(body.filename(), body.content_type(), body.size(), body.bytes().length(), body.text().utf8().sha256().to_hex())
"#;

const BOUNDARY: &str = "----corvidboundaryOnBothServers";

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// One request as a test sends it: its `Content-Type` and its body.
struct Sent {
    content_type: String,
    body: Vec<u8>,
}

/// A multipart body with `fields` before one file part, or none.
fn multipart(fields: &[(&str, &str)], file: Option<(&str, &str, &[u8])>) -> Sent {
    let mut body = Vec::new();
    for (name, value) in fields {
        body.extend_from_slice(format!("--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n").as_bytes());
    }
    if let Some((filename, content_type, content)) = file {
        body.extend_from_slice(format!("--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: {content_type}\r\n\r\n").as_bytes());
        body.extend_from_slice(content);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
    Sent { content_type: format!("multipart/form-data; boundary={BOUNDARY}"), body }
}

/// The status and body of `POST /notes` with `sent`. A server that answers
/// before reading the whole body may close the connection while it is
/// still being written; the answer is read all the same.
fn post(port: u16, sent: &Sent) -> (u16, serde_json::Value) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
    let head = format!(
        "POST /notes HTTP/1.1\r\nHost: localhost\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        sent.content_type,
        sent.body.len()
    );
    let _ = stream.write_all(head.as_bytes()).and_then(|()| stream.write_all(&sent.body));
    let mut raw = Vec::new();
    let _ = stream.read_to_end(&mut raw);
    let text = String::from_utf8_lossy(&raw).into_owned();
    let status = text.split_whitespace().nth(1).and_then(|status| status.parse().ok()).unwrap_or(0);
    let body = text.split("\r\n\r\n").nth(1).unwrap_or("");
    (status, serde_json::from_str(body).unwrap_or_else(|_| serde_json::Value::String(body.to_string())))
}

fn requests() -> Vec<(&'static str, Sent)> {
    vec![
        ("a text file", multipart(&[], Some(("note.txt", "text/plain", b"buy milk")))),
        ("a field before the file", multipart(&[("title", "groceries")], Some(("note.txt", "text/plain", b"and eggs")))),
        ("bytes that are not UTF-8", multipart(&[], Some(("odd.txt", "text/plain", b"caf\xe9 \xff")))),
        ("an empty file", multipart(&[], Some(("empty.txt", "text/plain", b"")))),
        ("a file of another media type", multipart(&[], Some(("photo.png", "image/png", b"\x89PNG\r\n\x1a\n")))),
        ("a file over the limit", multipart(&[], Some(("long.txt", "text/plain", &[b'a'; 25])))),
        ("a file far over the limit", multipart(&[], Some(("huge.txt", "text/plain", &vec![b'a'; 300 * 1024])))),
        ("no file part", multipart(&[("title", "groceries")], None)),
        ("no boundary", Sent { content_type: "application/json".into(), body: br#"{"note":"buy milk"}"#.to_vec() }),
    ]
}

#[test]
fn both_servers_receive_an_upload_and_refuse_the_same_requests_alike() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    let (serve_runs, built_runs) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let mut serve = Command::new(env!("CARGO_BIN_EXE_corvid"));
    serve.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).env("CORVID_TEST_TRACE_DIR", serve_runs.path()).current_dir(dir.path()).stderr(Stdio::inherit());
    let (child, port) = serve_support::serve_on_its_own_port(&mut serve);
    let served = Running(child);
    let from_serve: Vec<_> = requests().iter().map(|(_, sent)| post(port, sent)).collect();
    drop(served);
    let (child, port) = serve_support::serve_on_its_own_port(serve_support::built_server(dir.path()).env("CORVID_TEST_TRACE_DIR", built_runs.path()).stderr(Stdio::inherit()));
    let built = Running(child);
    let from_built: Vec<_> = requests().iter().map(|(_, sent)| post(port, sent)).collect();
    drop(built);

    let names: Vec<_> = requests().into_iter().map(|(name, _)| name).collect();
    // What `corvid serve` answers, so the comparison below compares answers
    // worth comparing.
    // The handler answers with a digest of the text it read, so no file's
    // content reaches a trace through its answer.
    let digest = |text: &str| corvid_crypto::sha256(&corvid_crypto::Bytes::from_utf8_text(text)).to_hex();
    assert_eq!(from_serve[0], (200, serde_json::json!({ "name": "note.txt", "kind": "text/plain", "size": 8, "length": 8, "text_digest": digest("buy milk") })));
    assert_eq!(from_serve[2].1["text_digest"], serde_json::json!(digest("caf\u{fffd} \u{fffd}")), "bytes that are not UTF-8 are read as U+FFFD");
    for (index, code) in [(4, "unsupported_media_type"), (5, "upload_too_large"), (6, "upload_too_large"), (7, "invalid_upload"), (8, "invalid_upload")] {
        assert_eq!((from_serve[index].0, &from_serve[index].1["error"]), (400, &serde_json::json!(code)), "{}: {:?}", names[index], from_serve[index]);
    }
    for ((name, serve), built) in names.iter().zip(&from_serve).zip(&from_built) {
        assert_eq!(built, serve, "{name}: the built server answers as corvid serve does");
    }

    // Each trace records an upload as its name, media type, size and
    // digest, the same on both servers, and holds no file's content.
    let (served_uploads, served_text) = recorded_uploads(serve_runs.path());
    let (built_uploads, built_text) = recorded_uploads(built_runs.path());
    assert!(served_uploads.iter().any(|upload| upload["filename"] == "note.txt" && upload["size"] == 8), "{served_uploads:?}");
    assert_eq!(built_uploads, served_uploads, "both servers record the same uploads");
    for (server, text) in [("corvid serve", &served_text), ("the built server", &built_text)] {
        for content in ["buy milk", "YnV5IG1pbGs", "and eggs", "YW5kIGVnZ3M"] {
            assert!(!text.contains(content), "{server}'s trace holds a file's content `{content}`");
        }
    }
}

/// Every upload the traces in `runs` record, sorted, and their whole text.
fn recorded_uploads(runs: &std::path::Path) -> (Vec<serde_json::Value>, String) {
    let mut text = String::new();
    let mut uploads = Vec::new();
    for entry in std::fs::read_dir(runs).unwrap().flatten() {
        let Ok(trace) = std::fs::read_to_string(entry.path()) else { continue };
        for line in trace.lines() {
            let Ok(event) = serde_json::from_str::<serde_json::Value>(line) else { continue };
            if event["kind"] == "run_started" {
                for arg in event["args"].as_array().into_iter().flatten() {
                    if arg.get("sha256").is_some() {
                        uploads.push(arg.clone());
                    }
                }
            }
        }
        text.push_str(&trace);
    }
    uploads.sort_by_key(|upload| upload.to_string());
    (uploads, text)
}

#[test]
fn a_route_that_holds_an_upload_on_disk_is_refused_at_build_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let program = PROGRAM.replace("@upload(max_bytes: 24, mime: \"text/plain\")", "@upload(max_mb: 8, mime: \"text/plain\", disk_over_mb: 1)");
    std::fs::write(dir.path().join("main.cor"), program).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_corvid")).args(["build", "main.cor", "--target=server"]).current_dir(dir.path()).output().unwrap();
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(!out.status.success(), "{said}");
    assert!(said.contains("route `POST /notes`") && said.contains("an upload held on disk (`disk_over_mb`)"), "{said}");
}
