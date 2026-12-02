//! Routes with media MR-1: `-> image png` and `-> audio mp3` answer the raw
//! bytes with the format's media type, after checking the bytes are that
//! format; a body whose bytes are anything else is refused, never sent as
//! the wrong thing. A page can point an `<img>` or `<audio>` element at the
//! route directly.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

fn corvid_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_corvid"))
}

struct Served(Child);
impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The status line, the headers and the body's bytes.
fn get(port: u16, path: &str) -> Option<(String, Vec<u8>)> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    write!(stream, "GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n").ok()?;
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).ok()?;
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n")?;
    Some((String::from_utf8_lossy(&raw[..split]).to_string(), raw[split + 4..].to_vec()))
}

fn wait_until_ready(port: u16) -> bool {
    let deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < deadline {
        if get(port, "/healthz").is_some_and(|(head, _)| head.starts_with("HTTP/1.1 200")) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    false
}

/// A PNG file's signature, as the program writes it in base64.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

const PROGRAM: &str = r#"traces: none

server app:
    route GET "/picture" -> image png:
        return match Bytes.from_base64("iVBORw0KGgo="):
            Ok(picture) -> picture
            Err(_) -> "".utf8()

    route GET "/not-audio" -> audio mp3:
        return "words, not sound".utf8()
"#;

#[test]
fn a_media_route_answers_raw_bytes_with_its_media_type_and_never_the_wrong_kind() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    let check = Command::new(corvid_bin()).current_dir(dir.path()).args(["check", "main.cor"]).output().unwrap();
    assert!(check.status.success(), "{}", String::from_utf8_lossy(&check.stderr));

    let port = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap().local_addr().unwrap().port();
    let child = Command::new(corvid_bin())
        .current_dir(dir.path())
        .args(["serve", "main.cor", "--listen", &format!("127.0.0.1:{port}")])
        .spawn()
        .unwrap();
    let _served = Served(child);
    assert!(wait_until_ready(port), "the server became ready");

    let (head, body) = get(port, "/picture").expect("answers");
    assert!(head.starts_with("HTTP/1.1 200"), "{head}");
    assert!(head.to_ascii_lowercase().contains("content-type: image/png"), "{head}");
    assert_eq!(body, PNG, "the raw bytes, not base64 inside JSON");

    // Bytes that are not the promised format are refused, never sent.
    let (head, body) = get(port, "/not-audio").expect("answers");
    assert!(head.starts_with("HTTP/1.1 500"), "{head}");
    assert!(!head.to_ascii_lowercase().contains("audio/mpeg"), "{head}");
    assert!(String::from_utf8_lossy(&body).contains("media_response_format"), "{}", String::from_utf8_lossy(&body));
}

#[test]
fn the_contract_names_the_exact_media_type() {
    let contract = corvid_driver::compile_to_application_contract_with_config(PROGRAM, "main.cor", "test", None).unwrap_or_else(|d| panic!("{d:#?}"));
    let media = |path: &str| contract.routes.iter().find(|r| r.path == path).and_then(|r| r.response_media_type.clone());
    assert_eq!(media("/picture").as_deref(), Some("image/png"));
    assert_eq!(media("/not-audio").as_deref(), Some("audio/mpeg"));
}
