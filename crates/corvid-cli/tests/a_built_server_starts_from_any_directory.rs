//! A built server finds its handlers beside itself, where `corvid build`
//! put them, whatever directory it is started from and however the build
//! was given the program's path. When they are not there, it refuses to
//! start and names where it looked.

mod serve_support;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const NOTES: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        reader: "notes.read"

traces: none

server notes:
    route GET "/notes" -> json String requires anyone:
        return "kept"
"#;

struct Guard(Child);

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Build `main.cor` in `project`, naming it by a relative path as a person
/// in that directory would.
fn build(project: &Path) {
    std::fs::write(project.join("main.cor"), NOTES).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_corvid")).args(["build", "main.cor", "--target=server"]).current_dir(project).env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE").output().unwrap();
    assert!(out.status.success(), "build: {}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
}

fn server(project: &Path) -> std::path::PathBuf {
    project.join("target").join("server").join(if cfg!(windows) { "main_server.exe" } else { "main_server" })
}

/// Start the built server from `cwd`, with every setting a server that
/// signs people in needs.
fn start(project: &Path, cwd: &Path) -> Child {
    std::fs::create_dir_all(cwd.join("state")).unwrap();
    Command::new(server(project))
        .env("CORVID_PORT", "0")
        .env("CORVID_SERVE_DATA_DIR", cwd.join("state"))
        .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
        .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
        .env("CORVID_PUBLIC_URL", "http://127.0.0.1")
        .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
        .current_dir(cwd)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

fn get(port: u16, path: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    write!(stream, "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n").unwrap();
    let mut raw = String::new();
    stream.read_to_string(&mut raw).unwrap();
    raw
}

#[test]
fn a_built_server_started_from_another_directory_serves_its_routes() {
    let project = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    build(project.path());
    let mut child = Guard(start(project.path(), elsewhere.path()));
    let mut stderr = child.0.stderr.take().unwrap();
    let mut reader = BufReader::new(child.0.stdout.take().unwrap());
    let mut line = String::new();
    let start = Instant::now();
    while line.is_empty() && start.elapsed() < Duration::from_secs(20) {
        if reader.read_line(&mut line).unwrap() == 0 {
            break;
        }
    }
    if line.is_empty() {
        let mut said = String::new();
        let _ = stderr.read_to_string(&mut said);
        panic!("the server did not start from another directory: {said}");
    }
    let port = line.trim().rsplit(':').next().and_then(|port| port.parse().ok()).unwrap_or_else(|| panic!("unexpected server stdout line: {line:?}"));
    let answer = get(port, "/notes");
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    assert!(answer.ends_with("\"kept\""), "{answer}");
}

#[test]
fn a_built_server_without_its_handlers_names_where_it_looked() {
    let project = tempfile::tempdir().unwrap();
    build(project.path());
    let bin = project.path().join("target").join("bin");
    std::fs::rename(&bin, project.path().join("target").join("moved")).unwrap();
    let out = start(project.path(), project.path()).wait_with_output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{said}");
    assert!(said.contains("this server cannot start: its handlers are not at `"), "{said}");
    assert!(said.contains(&format!("{}", Path::new("target").join("bin").join(if cfg!(windows) { "main-routes.exe" } else { "main-routes" }).display())), "{said}");
    assert!(!said.contains("settings are fixed"), "a missing file is not a setting: {said}");
}
