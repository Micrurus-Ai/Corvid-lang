//! An Ollama embedding model is called at `OLLAMA_BASE_URL`, where a prompt
//! is, on the interpreter and in a built program. It was always called on
//! this computer, so a program whose Ollama runs on another machine could
//! ask it questions and not embed a text.

use std::io::{Read, Write};
use std::process::Command;

const PROGRAM: &str = r#"effect local_call:
    cost: $0.0

model nearby:
    provider: ollama
    name: "nomic-embed-text"
    embeds: 2
    effects: local_call

agent main() -> List<Float>:
    return nearby.embed("milk").values()
"#;

/// A stand-in Ollama that answers one embedding to each request, and what
/// it was asked.
fn stand_in() -> (String, std::sync::mpsc::Receiver<String>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let (asked, asks) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let (mut request, mut buffer) = (Vec::new(), [0u8; 4096]);
            while !String::from_utf8_lossy(&request).contains("milk") {
                match stream.read(&mut buffer) {
                    Ok(read) if read > 0 => request.extend_from_slice(&buffer[..read]),
                    _ => break,
                }
            }
            let _ = asked.send(String::from_utf8_lossy(&request).to_string());
            let body = r#"{"embeddings":[[0.5,-0.25]]}"#;
            let _ = write!(stream, "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
        }
    });
    (address, asks)
}

#[test]
fn an_embedding_is_asked_of_the_ollama_the_environment_names() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    for target in ["interp", "native"] {
        let (address, asks) = stand_in();
        let ran = Command::new(env!("CARGO_BIN_EXE_corvid"))
            .current_dir(dir.path())
            .args(["run", "--target", target, "main.cor"])
            .env("OLLAMA_BASE_URL", &address)
            .env("NO_PROXY", "127.0.0.1")
            .output()
            .unwrap();
        let (out, err) = (String::from_utf8_lossy(&ran.stdout).to_string(), String::from_utf8_lossy(&ran.stderr).to_string());
        assert!(ran.status.success(), "on {target}: {out}\n{err}");
        assert!(out.contains("[0.5,-0.25]"), "on {target}: {out}\n{err}");
        let asked = asks.try_recv().unwrap_or_else(|_| panic!("on {target}, the server was not asked"));
        assert!(asked.starts_with("POST /api/embed ") && asked.contains("nomic-embed-text"), "on {target}: {asked}");
    }
}
