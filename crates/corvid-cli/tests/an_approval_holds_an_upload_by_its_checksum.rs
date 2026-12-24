//! A route that takes a file and asks a person first holds the file by its
//! checksum while the approval waits
//! (`docs/proposals/an-approval-holds-an-upload-by-its-checksum.md`).
//!
//! The file is kept in a private folder beside the held requests, and the
//! held request names it by its SHA-256, never holding its bytes. The
//! reviewer reads its name, media type, size and checksum. Approving runs
//! the handler on the same bytes, and a file changed while held refuses
//! the run. The file is deleted once the approval is decided or denied. At
//! start, a file no held request names is removed once it is an hour old.
//!
//! This runs on a built server. `corvid serve` still refuses such a route
//! with a data directory until its held arguments are written through the
//! same code; this test then runs on both servers and compares them.

mod serve_support;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, SystemTime};

use serde_json::{json, Value};

const CLAIMS: &str = r#"identity staff:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        clerk: "claims.file"
        reviewer: "approvals.decide"

type Filed:
    name: String
    size: Int
    digest: String

traces:
    location: env("CORVID_TEST_TRACE_DIR")
    keep: 720 hours

server claims:
    @approval(role: "reviewer", risk: "claim", data: "internal", expires_ms: 900000, max_cost_usd: $0.0, irreversible: false)
    @upload(max_mb: 8, mime: "text/plain")
    route POST "/claims" body Upload<Text> -> json Filed requires authenticated:
        approve FileClaim(body)
        return Filed(body.filename(), body.size(), body.bytes().sha256().to_hex())

    @approval(role: "reviewer", risk: "claim", data: "internal", expires_ms: 900000, max_cost_usd: $0.0, irreversible: false)
    @upload(max_mb: 8, mime: "text/plain", disk_over_mb: 1)
    route POST "/large-claims" body Upload<Text> -> json Filed requires authenticated:
        approve FileClaim(body)
        return Filed(body.filename(), body.size(), body.bytes().sha256().to_hex())
"#;

const BOUNDARY: &str = "----corvidboundaryKeptForApproval";

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The built server of [`CLAIMS`], its data directory, a clerk who files
/// and a reviewer who decides.
struct Desk {
    dir: tempfile::TempDir,
    data: PathBuf,
    traces: PathBuf,
    clerk: Vec<(String, String)>,
    reviewer: Vec<(String, String)>,
}

impl Desk {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("main.cor"), CLAIMS).unwrap();
        let data = dir.path().join("state");
        let traces = dir.path().join("traces");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::create_dir_all(&traces).unwrap();
        let clerk = serve_support::seed_actor(&data, "hana", "clerk");
        let reviewer = serve_support::seed_actor(&data, "mo", "reviewer");
        Desk { dir, data, traces, clerk, reviewer }
    }

    /// Start the server, built the first time.
    fn start(&self) -> (Running, u16) {
        let server = self.dir.path().join("target").join("server").join(if cfg!(windows) { "main_server.exe" } else { "main_server" });
        let mut command = if server.exists() {
            let mut command = Command::new(&server);
            command.env("CORVID_PORT", "0").current_dir(self.dir.path());
            command
        } else {
            serve_support::built_server(self.dir.path())
        };
        command
            .env("CORVID_SERVE_DATA_DIR", &self.data)
            .env("CORVID_TEST_TRACE_DIR", &self.traces)
            .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
            .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
            .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
            .stderr(Stdio::null());
        let (child, port) = serve_support::serve_on_its_own_port(&mut command);
        (Running(child), port)
    }

    fn kept_dir(&self) -> PathBuf {
        self.data.join("kept_uploads")
    }

    /// The names of the files kept for approval.
    fn kept(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.kept_dir())
            .map(|entries| entries.flatten().filter_map(|entry| entry.file_name().into_string().ok()).collect())
            .unwrap_or_default();
        names.sort();
        names
    }

    /// The upload argument the request held for `id` is stored with: the
    /// handler's arguments are also its query and its caller.
    fn held_upload(&self, id: &str) -> Value {
        let held = corvid_runtime::held_requests::HeldRequestStore::open(&self.data).unwrap().get(id).unwrap().expect("the request is held");
        let uploads: Vec<Value> = held.arguments.into_iter().filter(|argument| argument.get("filename").is_some()).collect();
        assert_eq!(uploads.len(), 1, "one upload argument is held: {uploads:?}");
        uploads.into_iter().next().unwrap()
    }

    /// Everything the traces hold, as text.
    fn traced(&self) -> String {
        let mut all = String::new();
        let mut dirs = vec![self.traces.clone()];
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                    dirs.push(entry.path());
                } else {
                    all.push_str(&String::from_utf8_lossy(&std::fs::read(entry.path()).unwrap_or_default()));
                }
            }
        }
        all
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    corvid_crypto::sha256(&corvid_crypto::Bytes::new(bytes)).to_hex()
}

/// `POST path` as `who`, with one file part named `filename` holding `file`.
fn post_file(port: u16, path: &str, filename: &str, file: &[u8], who: &[(String, String)]) -> (u16, Value) {
    let mut body = format!("--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: text/plain\r\n\r\n").into_bytes();
    body.extend_from_slice(file);
    body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
    let mut head = format!(
        "POST {path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: multipart/form-data; boundary={BOUNDARY}\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    for (name, value) in who {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    let _ = stream.write_all(head.as_bytes()).and_then(|()| stream.write_all(&body));
    let mut raw = Vec::new();
    let _ = stream.read_to_end(&mut raw);
    let text = String::from_utf8_lossy(&raw).into_owned();
    let status = text.split_whitespace().nth(1).and_then(|status| status.parse().ok()).unwrap_or(0);
    let body = text.split("\r\n\r\n").nth(1).unwrap_or("");
    (status, serde_json::from_str(body).unwrap_or_else(|_| Value::String(body.to_string())))
}

fn send(port: u16, method: &str, path: &str, who: &[(String, String)]) -> (u16, Value) {
    let (status, _, answer) = serve_support::request(port, method, path, "", who).expect("the server answers");
    (status, answer)
}

fn approval_id(answer: &Value) -> String {
    answer["approval_id"].as_str().unwrap_or_else(|| panic!("an approval id in {answer}")).to_string()
}

#[test]
fn an_upload_behind_an_approval_is_held_by_its_checksum_and_run_on_the_same_bytes() {
    let desk = Desk::new();
    let (_server, port) = desk.start();
    let claim = b"claim 41: the parcel arrived broken";
    let digest = sha256_hex(claim);

    // Filed: the request waits, and the file is kept privately, named at
    // random, the held request naming it by its checksum.
    let (status, asked) = post_file(port, "/claims", "claim.txt", claim, &desk.clerk);
    assert_eq!(status, 202, "{asked}");
    let id = approval_id(&asked);
    let kept = desk.kept();
    assert_eq!(kept.len(), 1, "one file is kept: {kept:?}");
    assert!(!kept[0].contains("claim"), "a kept file is never named after the person's file: {kept:?}");
    assert!(!corvid_runtime::private_dir::others_can_read(&desk.kept_dir()).unwrap(), "the kept folder is private");
    assert!(!corvid_runtime::private_dir::others_can_read(&desk.kept_dir().join(&kept[0])).unwrap(), "a kept file is private");
    assert_eq!(std::fs::read(desk.kept_dir().join(&kept[0])).unwrap(), claim);
    assert_eq!(
        desk.held_upload(&id),
        json!({ "filename": "claim.txt", "content_type": "text/plain", "size": claim.len(), "sha256": digest, "kept": kept[0] }),
        "the held request names the file by its checksum and never holds its bytes"
    );

    // The reviewer reads what was sent, never the file's bytes or where
    // it is kept.
    let (status, shown) = send(port, "GET", &format!("/__approvals/{id}"), &desk.reviewer);
    assert_eq!(status, 200, "{shown}");
    assert_eq!(shown["arguments"], json!([{ "filename": "claim.txt", "content_type": "text/plain", "size": claim.len(), "sha256": digest }]), "{shown}");
    assert!(!shown.to_string().contains(&kept[0]), "the reviewer never sees the kept name: {shown}");

    // Approved: the handler runs on the same bytes, and the file is gone.
    let (status, done) = send(port, "POST", &format!("/__approvals/{id}/approve"), &desk.reviewer);
    assert_eq!(status, 200, "{done}");
    assert_eq!(done["result"], json!({ "name": "claim.txt", "size": claim.len(), "digest": digest }), "{done}");
    assert!(desk.kept().is_empty(), "decided: the kept file is deleted");

    // The trace records the upload by its checksum, never the kept name.
    let traced = desk.traced();
    assert!(traced.contains(&digest), "the trace records the checksum");
    assert!(!traced.contains(&kept[0]), "the trace never names the kept file");
}

#[test]
fn the_same_file_sent_again_joins_the_waiting_approval_and_is_kept_once() {
    let desk = Desk::new();
    let (_server, port) = desk.start();
    let claim = b"claim 42: the parcel never came";
    let (status, first) = post_file(port, "/claims", "claim.txt", claim, &desk.clerk);
    assert_eq!(status, 202, "{first}");
    let (status, again) = post_file(port, "/claims", "claim.txt", claim, &desk.clerk);
    assert_eq!(status, 202, "{again}");
    assert_eq!(approval_id(&again), approval_id(&first), "the same file sent again joins the request that waits");
    assert_eq!(desk.kept().len(), 1, "the second copy is never kept: {:?}", desk.kept());

    // Another file is a request of its own.
    let (status, other) = post_file(port, "/claims", "claim.txt", b"claim 43: a different file", &desk.clerk);
    assert_eq!(status, 202, "{other}");
    assert_ne!(approval_id(&other), approval_id(&first));
    assert_eq!(desk.kept().len(), 2);
}

#[test]
fn a_kept_file_changed_while_held_refuses_the_run_and_a_denial_deletes_it() {
    let desk = Desk::new();
    let (_server, port) = desk.start();
    let (status, asked) = post_file(port, "/claims", "claim.txt", b"the parcel arrived broken", &desk.clerk);
    assert_eq!(status, 202, "{asked}");
    let id = approval_id(&asked);
    let kept = desk.kept_dir().join(&desk.kept()[0]);
    std::fs::write(&kept, b"the parcel arrived whole").unwrap();

    let (status, refused) = send(port, "POST", &format!("/__approvals/{id}/approve"), &desk.reviewer);
    assert_eq!(status, 500, "{refused}");
    assert_eq!(refused["detail"], "the file this request was held with is gone or changed", "{refused}");
    assert_eq!(refused["approval_status"], "pending", "{refused}");
    let last_error = corvid_runtime::held_requests::HeldRequestStore::open(&desk.data).unwrap().last_error(&id);
    assert_eq!(last_error.as_deref(), Some("the file this request was held with is gone or changed"), "the reviewer reads why");

    let (status, denied) = send(port, "POST", &format!("/__approvals/{id}/deny"), &desk.reviewer);
    assert_eq!(status, 200, "{denied}");
    assert!(desk.kept().is_empty(), "denied: the kept file is deleted");
}

#[test]
fn a_large_upload_held_on_disk_is_kept_and_read_only_when_the_approved_run_asks() {
    let desk = Desk::new();
    let (_server, port) = desk.start();
    let large: Vec<u8> = (0..2 * 1024 * 1024).map(|i| b'a' + (i % 26) as u8).collect();
    let (status, asked) = post_file(port, "/large-claims", "photos.txt", &large, &desk.clerk);
    assert_eq!(status, 202, "{asked}");
    let id = approval_id(&asked);
    assert_eq!(desk.held_upload(&id)["sha256"], sha256_hex(&large), "the checksum computed while the file arrived");
    let uploads = desk.data.join("uploads");
    let left: Vec<_> = std::fs::read_dir(&uploads).into_iter().flatten().flatten().filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file())).collect();
    assert!(left.is_empty(), "the received file was moved into the kept folder, not left behind: {left:?}");

    let (status, done) = send(port, "POST", &format!("/__approvals/{id}/approve"), &desk.reviewer);
    assert_eq!(status, 200, "{done}");
    assert_eq!(done["result"]["digest"], json!(sha256_hex(&large)), "{done}");
    assert!(desk.kept().is_empty(), "decided: the kept file is deleted");
}

#[test]
fn the_start_sweep_spares_a_new_unnamed_file_and_removes_an_old_one() {
    let desk = Desk::new();
    let (server, port) = desk.start();
    let (status, asked) = post_file(port, "/claims", "claim.txt", b"waiting", &desk.clerk);
    assert_eq!(status, 202, "{asked}");
    let named = desk.kept()[0].clone();
    drop(server);

    // Left by a server that stopped between keeping a file and holding its
    // request: one long ago, one a moment ago.
    let old = "0123456789abcdef0123456789abcdef";
    let new = "fedcba9876543210fedcba9876543210";
    for name in [old, new] {
        std::fs::write(desk.kept_dir().join(name), b"left behind").unwrap();
    }
    let two_hours_ago = SystemTime::now() - Duration::from_secs(2 * 60 * 60);
    std::fs::File::options().write(true).open(desk.kept_dir().join(old)).unwrap().set_modified(two_hours_ago).unwrap();
    std::fs::File::options().write(true).open(desk.kept_dir().join(&named)).unwrap().set_modified(two_hours_ago).unwrap();

    let (_server, _) = desk.start();
    let kept = desk.kept();
    assert!(!kept.contains(&old.to_string()), "an hour-old file no request names is removed: {kept:?}");
    assert!(kept.contains(&new.to_string()), "a new file is spared: another server may be about to name it: {kept:?}");
    assert!(kept.contains(&named), "a file a held request names is never swept, however old: {kept:?}");
}
