//! A route with a media answer on both servers: `corvid serve` and the
//! server `corvid build --target server` makes check the bytes are the
//! promised format, by one check (`corvid_runtime::media_answer_mismatch`),
//! and send them raw under its media type, or answer `500
//! media_response_format` with the same sentence. A route never sends
//! something other than it promises.

mod serve_support;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

const PROGRAM: &str = r#"traces: none

server app:
    route GET "/picture" -> image png:
        return match Bytes.from_base64("iVBORw0KGgo="):
            Ok(picture) -> picture
            Err(_) -> "".utf8()

    route GET "/not-audio" -> audio mp3:
        return "words, not sound".utf8()

    route GET "/jpeg-said-png" -> image png:
        return match Bytes.from_hex("ffd8ffe000104a464946"):
            Ok(picture) -> picture
            Err(_) -> "".utf8()
"#;

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start(mut command: Command) -> (Running, u16) {
    let (child, port) = serve_support::serve_on_its_own_port(command.stderr(Stdio::inherit()));
    (Running(child), port)
}

/// The status, the media type and the body's bytes of `GET path`.
fn get(port: u16, path: &str) -> (u16, String, Vec<u8>) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
    write!(stream, "GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n").unwrap();
    let mut raw = Vec::new();
    let _ = stream.read_to_end(&mut raw);
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n").expect("an answer");
    let head = String::from_utf8_lossy(&raw[..split]).to_ascii_lowercase();
    let status = head.split_whitespace().nth(1).and_then(|status| status.parse().ok()).unwrap_or(0);
    let media_type = head.lines().find_map(|line| line.strip_prefix("content-type: ")).unwrap_or_default().to_string();
    let mut body = raw[split + 4..].to_vec();
    if head.contains("transfer-encoding: chunked") {
        body = unchunked(&body);
    }
    (status, media_type, body)
}

fn unchunked(mut raw: &[u8]) -> Vec<u8> {
    let mut body = Vec::new();
    while let Some(end) = raw.windows(2).position(|w| w == b"\r\n") {
        let size = usize::from_str_radix(String::from_utf8_lossy(&raw[..end]).trim(), 16).unwrap_or(0);
        if size == 0 {
            break;
        }
        body.extend_from_slice(&raw[end + 2..end + 2 + size]);
        raw = &raw[end + 2 + size + 2..];
    }
    body
}

fn answers(port: u16) -> Vec<(u16, String, Vec<u8>)> {
    ["/picture", "/not-audio", "/jpeg-said-png"].iter().map(|path| get(port, path)).collect()
}

#[test]
fn both_servers_send_the_promised_media_and_refuse_anything_else_alike() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    let served = {
        let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
        command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE").current_dir(dir.path());
        command
    };
    let (serve, serve_port) = start(served);
    let from_serve = answers(serve_port);
    drop(serve);
    let (built, built_port) = start(serve_support::built_server(dir.path()));
    let from_built = answers(built_port);
    drop(built);

    assert_eq!((from_serve[0].0, from_serve[0].1.as_str(), from_serve[0].2.as_slice()), (200, "image/png", b"\x89PNG\r\n\x1a\n".as_slice()));
    for (refused, said) in [(&from_serve[1], "bytes that are not audio"), (&from_serve[2], "gave `image/jpeg`")] {
        let body = String::from_utf8_lossy(&refused.2);
        assert_eq!(refused.0, 500, "{body}");
        assert!(body.contains("media_response_format") && body.contains(said), "{body}");
    }
    assert_eq!(from_built, from_serve, "the built server answers each media route as corvid serve does");
}
