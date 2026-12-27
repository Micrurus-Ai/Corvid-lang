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
//! Each test runs the same program on `corvid serve` and on a built
//! server, each with a data directory of its own, and compares what the
//! two give: what the reviewer is shown, what the trace records of the
//! file, the approved run's answer and the refusal of a changed file.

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

/// The two servers every test runs on.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Server {
    Serve,
    Built,
}

const BOTH: [Server; 2] = [Server::Serve, Server::Built];

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// [`CLAIMS`] on one server, its data directory, a clerk who files and a
/// reviewer who decides.
struct Desk {
    server: Server,
    dir: tempfile::TempDir,
    data: PathBuf,
    traces: PathBuf,
    clerk: Vec<(String, String)>,
    reviewer: Vec<(String, String)>,
}

impl Desk {
    fn new(server: Server) -> Self {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("main.cor"), CLAIMS).unwrap();
        let data = dir.path().join("state");
        let traces = dir.path().join("traces");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::create_dir_all(&traces).unwrap();
        let clerk = serve_support::seed_actor(&data, "hana", "clerk");
        let reviewer = serve_support::seed_actor(&data, "mo", "reviewer");
        Desk { server, dir, data, traces, clerk, reviewer }
    }

    /// Start the server: `corvid serve`, or the built server, built the
    /// first time.
    fn start(&self) -> (Running, u16) {
        let mut command = self.command();
        command.env("CORVID_SERVE_DATA_DIR", &self.data);
        let (child, port) = serve_support::serve_on_its_own_port(&mut command);
        (Running(child), port)
    }

    /// The command that starts the server, with everything but its data
    /// directory.
    fn command(&self) -> Command {
        let mut command = match self.server {
            Server::Serve => {
                let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
                command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(self.dir.path());
                command
            }
            Server::Built => {
                let server = self.dir.path().join("target").join("server").join(if cfg!(windows) { "main_server.exe" } else { "main_server" });
                if server.exists() {
                    let mut command = Command::new(&server);
                    command.env("CORVID_PORT", "0").current_dir(self.dir.path());
                    command
                } else {
                    serve_support::built_server(self.dir.path())
                }
            }
        };
        command
            .env("CORVID_TEST_TRACE_DIR", &self.traces)
            .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
            .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
            .env("CORVID_PUBLIC_URL", "http://127.0.0.1")
            .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
            .stderr(Stdio::null());
        command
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
                    all.push('\n');
                }
            }
        }
        all
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    corvid_crypto::sha256(&corvid_crypto::Bytes::new(bytes)).to_hex()
}

/// Every distinct record of the file with `digest` that `traced` holds:
/// each JSON object, however deep in a trace's event, whose `sha256` is
/// `digest`.
fn records_of_the_file(traced: &str, digest: &str) -> Vec<Value> {
    fn walk(value: &Value, digest: &str, found: &mut Vec<Value>) {
        match value {
            Value::Object(fields) => {
                if fields.get("sha256").and_then(Value::as_str) == Some(digest) && !found.contains(value) {
                    found.push(value.clone());
                }
                fields.values().for_each(|field| walk(field, digest, found));
            }
            Value::Array(items) => items.iter().for_each(|item| walk(item, digest, found)),
            _ => {}
        }
    }
    let mut found = Vec::new();
    for line in traced.lines() {
        if let Ok(event) = serde_json::from_str::<Value>(line) {
            walk(&event, digest, &mut found);
        }
    }
    found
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

/// What one server gave: the reviewer's view of the arguments, the
/// approved run's answer, and the trace's records of the file.
#[derive(Debug, PartialEq)]
struct Seen {
    shown: Value,
    result: Value,
    traced: Vec<Value>,
}

#[test]
fn an_upload_behind_an_approval_is_held_by_its_checksum_and_run_on_the_same_bytes_on_both_servers() {
    let seen: Vec<Seen> = BOTH.into_iter().map(held_by_its_checksum_and_run_on_the_same_bytes).collect();
    assert_eq!(seen[0], seen[1], "corvid serve and a built server show, run and record the file alike");
}

fn held_by_its_checksum_and_run_on_the_same_bytes(server: Server) -> Seen {
    let desk = Desk::new(server);
    let (_server, port) = desk.start();
    let claim = b"claim 41: the parcel arrived broken";
    let digest = sha256_hex(claim);

    // Filed: the request waits, and the file is kept privately, named at
    // random, the held request naming it by its checksum.
    let (status, asked) = post_file(port, "/claims", "claim.txt", claim, &desk.clerk);
    assert_eq!(status, 202, "{server:?}: {asked}");
    let id = approval_id(&asked);
    let kept = desk.kept();
    assert_eq!(kept.len(), 1, "{server:?}: one file is kept: {kept:?}");
    assert!(!kept[0].contains("claim"), "{server:?}: a kept file is never named after the person's file: {kept:?}");
    assert!(!corvid_runtime::private_dir::others_can_read(&desk.kept_dir()).unwrap(), "{server:?}: the kept folder is private");
    assert!(!corvid_runtime::private_dir::others_can_read(&desk.kept_dir().join(&kept[0])).unwrap(), "{server:?}: a kept file is private");
    assert_eq!(std::fs::read(desk.kept_dir().join(&kept[0])).unwrap(), claim);
    assert_eq!(
        desk.held_upload(&id),
        json!({ "filename": "claim.txt", "content_type": "text/plain", "size": claim.len(), "sha256": digest, "kept": kept[0] }),
        "{server:?}: the held request names the file by its checksum and never holds its bytes"
    );

    // The reviewer reads what was sent, never the file's bytes or where
    // it is kept, in the approval's JSON and on the approvals page.
    let (status, shown) = send(port, "GET", &format!("/__approvals/{id}"), &desk.reviewer);
    assert_eq!(status, 200, "{server:?}: {shown}");
    assert_eq!(shown["arguments"], json!([{ "filename": "claim.txt", "content_type": "text/plain", "size": claim.len(), "sha256": digest }]), "{server:?}: {shown}");
    assert!(!shown.to_string().contains(&kept[0]), "{server:?}: the reviewer never sees the kept name: {shown}");
    let (status, listed) = send(port, "GET", "/__approvals", &desk.reviewer);
    assert_eq!(status, 200, "{server:?}: {listed}");
    let listed = listed.to_string();
    assert!(listed.contains(&digest) && !listed.contains(&kept[0]) && !listed.contains("parcel"), "{server:?}: {listed}");

    // Approved: the handler runs on the same bytes, and the file is gone.
    let (status, done) = send(port, "POST", &format!("/__approvals/{id}/approve"), &desk.reviewer);
    assert_eq!(status, 200, "{server:?}: {done}");
    assert_eq!(done["result"], json!({ "name": "claim.txt", "size": claim.len(), "digest": digest }), "{server:?}: {done}");
    assert!(desk.kept().is_empty(), "{server:?}: decided: the kept file is deleted");

    // The trace records the upload by its checksum, never the kept name,
    // a path into the data directory, or the file's bytes.
    let traced = desk.traced();
    assert!(traced.contains(&digest), "{server:?}: the trace records the checksum");
    assert!(!traced.contains(&kept[0]), "{server:?}: the trace never names the kept file");
    assert!(!traced.contains("parcel arrived broken"), "{server:?}: the trace never holds the file's bytes");
    assert!(!traced.contains(&desk.data.display().to_string()), "{server:?}: the trace never names the data directory");
    let records = records_of_the_file(&traced, &digest);
    assert!(!records.is_empty(), "{server:?}: the trace records the file");
    Seen { shown: shown["arguments"].clone(), result: done["result"].clone(), traced: records }
}

#[test]
fn the_same_file_sent_again_joins_the_waiting_approval_and_is_kept_once_on_both_servers() {
    for server in BOTH {
        let desk = Desk::new(server);
        let (_server, port) = desk.start();
        let claim = b"claim 42: the parcel never came";
        let (status, first) = post_file(port, "/claims", "claim.txt", claim, &desk.clerk);
        assert_eq!(status, 202, "{server:?}: {first}");
        let (status, again) = post_file(port, "/claims", "claim.txt", claim, &desk.clerk);
        assert_eq!(status, 202, "{server:?}: {again}");
        assert_eq!(approval_id(&again), approval_id(&first), "{server:?}: the same file sent again joins the request that waits");
        assert_eq!(desk.kept().len(), 1, "{server:?}: the second copy is never kept: {:?}", desk.kept());

        // The approval names the request by the file's checksum, never its
        // bytes.
        let approvals: String = ["approvals.sqlite", "approvals.sqlite-wal"]
            .iter()
            .map(|file| String::from_utf8_lossy(&std::fs::read(desk.data.join(file)).unwrap_or_default()).into_owned())
            .collect();
        assert!(approvals.contains(&sha256_hex(claim)), "{server:?}: the approval names the file by its checksum");
        let content = corvid_crypto::Bytes::new(claim);
        for written in [String::from_utf8_lossy(claim).into_owned(), content.to_base64(), content.to_base64_url()] {
            assert!(!approvals.contains(&written), "{server:?}: the approval store holds the file's bytes ({written})");
        }

        // Another file is a request of its own.
        let (status, other) = post_file(port, "/claims", "claim.txt", b"claim 43: a different file", &desk.clerk);
        assert_eq!(status, 202, "{server:?}: {other}");
        assert_ne!(approval_id(&other), approval_id(&first));
        assert_eq!(desk.kept().len(), 2, "{server:?}");
    }
}

#[test]
fn a_kept_file_changed_while_held_refuses_the_run_and_a_denial_deletes_it_on_both_servers() {
    let refused: Vec<(u16, Value, Value)> = BOTH.into_iter().map(changed_while_held_refuses_the_run).collect();
    assert_eq!(refused[0], refused[1], "both servers refuse a changed file alike");
}

fn changed_while_held_refuses_the_run(server: Server) -> (u16, Value, Value) {
    let desk = Desk::new(server);
    let (_server, port) = desk.start();
    let (status, asked) = post_file(port, "/claims", "claim.txt", b"the parcel arrived broken", &desk.clerk);
    assert_eq!(status, 202, "{server:?}: {asked}");
    let id = approval_id(&asked);
    let kept = desk.kept_dir().join(&desk.kept()[0]);
    std::fs::write(&kept, b"the parcel arrived whole").unwrap();

    let (status, refused) = send(port, "POST", &format!("/__approvals/{id}/approve"), &desk.reviewer);
    assert_eq!(status, 500, "{server:?}: {refused}");
    assert_eq!(refused["detail"], "the file this request was held with is gone or changed", "{server:?}: {refused}");
    assert_eq!(refused["approval_status"], "pending", "{server:?}: {refused}");
    let last_error = corvid_runtime::held_requests::HeldRequestStore::open(&desk.data).unwrap().last_error(&id);
    assert_eq!(last_error.as_deref(), Some("the file this request was held with is gone or changed"), "{server:?}: the reviewer reads why");

    let (status, denied) = send(port, "POST", &format!("/__approvals/{id}/deny"), &desk.reviewer);
    assert_eq!(status, 200, "{server:?}: {denied}");
    assert!(desk.kept().is_empty(), "{server:?}: denied: the kept file is deleted");
    (status, refused["detail"].clone(), refused["approval_status"].clone())
}

#[test]
fn a_large_upload_held_on_disk_is_kept_and_read_only_when_the_approved_run_asks_on_both_servers() {
    let results: Vec<Value> = BOTH.into_iter().map(large_upload_held_on_disk_is_kept).collect();
    assert_eq!(results[0], results[1], "both servers run the large file alike");
}

fn large_upload_held_on_disk_is_kept(server: Server) -> Value {
    let desk = Desk::new(server);
    let (_server, port) = desk.start();
    let large: Vec<u8> = (0..2 * 1024 * 1024).map(|i| b'a' + (i % 26) as u8).collect();
    let (status, asked) = post_file(port, "/large-claims", "photos.txt", &large, &desk.clerk);
    assert_eq!(status, 202, "{server:?}: {asked}");
    let id = approval_id(&asked);
    assert_eq!(desk.held_upload(&id)["sha256"], sha256_hex(&large), "{server:?}: the checksum computed while the file arrived");
    let uploads = desk.data.join("uploads");
    let left: Vec<_> = std::fs::read_dir(&uploads)
        .into_iter()
        .flatten()
        .flatten()
        .flat_map(|entry| if entry.file_type().is_ok_and(|kind| kind.is_dir()) { std::fs::read_dir(entry.path()).into_iter().flatten().flatten().collect() } else { vec![entry] })
        // Each received file is `<random>.upload`, beside its folder's lock.
        .filter(|entry| entry.path().extension().is_some_and(|extension| extension == "upload"))
        .collect();
    assert!(left.is_empty(), "{server:?}: the received file was moved into the kept folder, not left behind: {left:?}");

    let (status, done) = send(port, "POST", &format!("/__approvals/{id}/approve"), &desk.reviewer);
    assert_eq!(status, 200, "{server:?}: {done}");
    assert_eq!(done["result"]["digest"], json!(sha256_hex(&large)), "{server:?}: {done}");
    assert!(desk.kept().is_empty(), "{server:?}: decided: the kept file is deleted");
    done["result"].clone()
}

#[test]
fn the_start_sweep_spares_a_new_unnamed_file_and_removes_an_old_one_on_both_servers() {
    for server in BOTH {
        let desk = Desk::new(server);
        let (running, port) = desk.start();
        let (status, asked) = post_file(port, "/claims", "claim.txt", b"waiting", &desk.clerk);
        assert_eq!(status, 202, "{server:?}: {asked}");
        let named = desk.kept()[0].clone();
        drop(running);

        // Left by a server that stopped between keeping a file and holding
        // its request: one long ago, one a moment ago.
        let old = "0123456789abcdef0123456789abcdef";
        let new = "fedcba9876543210fedcba9876543210";
        for name in [old, new] {
            std::fs::write(desk.kept_dir().join(name), b"left behind").unwrap();
        }
        let two_hours_ago = SystemTime::now() - Duration::from_secs(2 * 60 * 60);
        std::fs::File::options().write(true).open(desk.kept_dir().join(old)).unwrap().set_modified(two_hours_ago).unwrap();
        std::fs::File::options().write(true).open(desk.kept_dir().join(&named)).unwrap().set_modified(two_hours_ago).unwrap();

        let (_running, _) = desk.start();
        let kept = desk.kept();
        assert!(!kept.contains(&old.to_string()), "{server:?}: an hour-old file no request names is removed: {kept:?}");
        assert!(kept.contains(&new.to_string()), "{server:?}: a new file is spared: another server may be about to name it: {kept:?}");
        assert!(kept.contains(&named), "{server:?}: a file a held request names is never swept, however old: {kept:?}");
    }
}

/// Without a data directory `corvid serve` keeps its approvals, and the
/// requests they hold, in memory: an upload stays as it arrived, nothing
/// is written to a kept folder, and a restart loses it with its approval.
/// The reviewer reads the same as with a data directory, and approving
/// runs the handler on the same bytes. (A built server always has a data
/// directory.)
#[test]
fn without_a_data_directory_corvid_serve_holds_an_upload_in_memory() {
    let desk = Desk::new(Server::Serve);
    let mut command = desk.command();
    command.arg("--dev-sign-in").env_remove("CORVID_SERVE_DATA_DIR");
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    let _running = Running(child);
    let clerk = dev_sign_in(port, "hana", "clerk");
    let reviewer = dev_sign_in(port, "mo", "reviewer");
    let claim = b"claim 44: the box was empty";
    let digest = sha256_hex(claim);

    let (status, asked) = post_file(port, "/claims", "claim.txt", claim, &clerk);
    assert_eq!(status, 202, "{asked}");
    let id = approval_id(&asked);
    assert!(!desk.kept_dir().exists(), "nothing is kept on disk without a data directory");
    let (status, shown) = send(port, "GET", &format!("/__approvals/{id}"), &reviewer);
    assert_eq!(status, 200, "{shown}");
    assert_eq!(shown["arguments"], json!([{ "filename": "claim.txt", "content_type": "text/plain", "size": claim.len(), "sha256": digest }]), "{shown}");

    let (status, done) = send(port, "POST", &format!("/__approvals/{id}/approve"), &reviewer);
    assert_eq!(status, 200, "{done}");
    assert_eq!(done["result"], json!({ "name": "claim.txt", "size": claim.len(), "digest": digest }), "{done}");
}

/// The headers a browser sends once `name` is signed in with `role` on the
/// development sign-in page.
fn dev_sign_in(port: u16, name: &str, role: &str) -> Vec<(String, String)> {
    let form = format!("name={name}&role={role}");
    let (status, headers, body) =
        serve_support::request_as(port, "POST", "/auth/dev", "application/x-www-form-urlencoded", &form, &[]).expect("the page answers");
    assert!((200..400).contains(&status), "{status}: {body}");
    let cookie = |wanted: &str| {
        headers
            .iter()
            .filter(|(name, _)| name == "set-cookie")
            .find_map(|(_, value)| value.split(';').next()?.strip_prefix(&format!("{wanted}=")).map(str::to_string))
            .unwrap_or_default()
    };
    let (session, csrf) = (cookie("corvid_session"), cookie("corvid_csrf"));
    vec![("Cookie".to_string(), format!("corvid_session={session}; corvid_csrf={csrf}")), ("X-CSRF-Token".to_string(), csrf)]
}
