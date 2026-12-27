//! Running one program that calls a provider over HTTP with `corvid run`,
//! on the interpreter and as a built binary (`--target native`), against
//! the same loopback provider, for a test that holds both engines to the
//! same value or refusal, the same words and the same requests sent.
//!
//! The provider is a loopback HTTP proxy. Both engines send their requests
//! for public names (`api.example.com`) to it through `HTTP_PROXY`, so the
//! egress policy sees the public name, as it would in production. Nothing
//! in the runtime lets a loopback address through for testing.

#![allow(dead_code)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex};

/// One request as the provider received it.
#[derive(Debug, Clone, PartialEq)]
pub struct Received {
    /// The request line, such as `GET http://api.example.com/status HTTP/1.1`.
    pub line: String,
    /// Every header, its name in lower case, in the order sent.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Received {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }
}

/// What the provider does with a request.
pub enum Answer {
    /// Write this whole HTTP response and close.
    Reply(String),
    /// Keep the connection open and never answer.
    Silence,
}

/// A whole HTTP/1.1 response with `status`, extra header lines and `body`.
pub fn reply(status: &str, headers: &[(&str, &str)], body: &str) -> Answer {
    let mut text = format!("HTTP/1.1 {status}\r\n");
    for (name, value) in headers {
        text.push_str(&format!("{name}: {value}\r\n"));
    }
    text.push_str(&format!("content-length: {}\r\nconnection: close\r\n\r\n{body}", body.len()));
    Answer::Reply(text)
}

/// The loopback provider: its proxy URL, its port and every request it has
/// received since the last [`Provider::take`].
pub struct Provider {
    pub proxy: String,
    pub port: u16,
    received: Arc<Mutex<Vec<Received>>>,
}

impl Provider {
    /// Start a provider that answers each request with `answer`.
    pub fn start(answer: impl Fn(&Received) -> Answer + Send + Sync + 'static) -> Provider {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let received = Arc::new(Mutex::new(Vec::new()));
        let kept = Arc::clone(&received);
        let answer = Arc::new(answer);
        std::thread::spawn(move || {
            for socket in listener.incoming() {
                let Ok(socket) = socket else { continue };
                let kept = Arc::clone(&kept);
                let answer = Arc::clone(&answer);
                std::thread::spawn(move || serve_one(socket, &kept, answer.as_ref()));
            }
        });
        Provider { proxy: format!("http://127.0.0.1:{port}"), port, received }
    }

    /// Every request received since the last call, oldest first.
    pub fn take(&self) -> Vec<Received> {
        std::mem::take(&mut *self.received.lock().unwrap())
    }
}

fn serve_one(socket: TcpStream, kept: &Mutex<Vec<Received>>, answer: &(dyn Fn(&Received) -> Answer + Send + Sync)) {
    let mut reader = BufReader::new(socket);
    let mut first = String::new();
    if reader.read_line(&mut first).is_err() || first.is_empty() {
        return;
    }
    let mut headers = Vec::new();
    loop {
        let mut line = String::new();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) if line == "\r\n" => break,
            Ok(_) => {
                if let Some((name, value)) = line.trim_end().split_once(':') {
                    headers.push((name.trim().to_ascii_lowercase(), value.trim().to_string()));
                }
            }
        }
    }
    let length = headers
        .iter()
        .find(|(n, _)| n == "content-length")
        .and_then(|(_, v)| v.parse::<usize>().ok())
        .unwrap_or(0);
    let mut body = vec![0; length];
    if reader.read_exact(&mut body).is_err() {
        return;
    }
    let request = Received { line: first.trim_end().to_string(), headers, body };
    let decided = answer(&request);
    kept.lock().unwrap().push(request);
    match decided {
        Answer::Reply(text) => {
            let _ = reader.get_mut().write_all(text.as_bytes());
        }
        // Hold the connection until the caller gives up on it.
        Answer::Silence => {
            let mut rest = Vec::new();
            let _ = reader.read_to_end(&mut rest);
        }
    }
}

/// A project directory holding `src/main.cor` and `corvid.toml`.
pub fn project(program: &str, manifest: &str) -> tempfile::TempDir {
    let project = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(project.path().join("src")).unwrap();
    std::fs::write(project.path().join("src/main.cor"), program).unwrap();
    std::fs::write(project.path().join("corvid.toml"), manifest).unwrap();
    project
}

/// `corvid run` of the project's program on `target`, given `args`, with
/// the provider standing in for the network.
pub fn run(project: &Path, target: &str, proxy: &str, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_corvid"))
        .current_dir(project)
        .args(["run", "src/main.cor", "--target", target, "--mode", "real"])
        .args(args)
        .env("CORVID_RUNTIME_STATICLIB_OVERRIDE", corvid_test_paths::linked_test_tools_staticlib())
        .env("HTTP_PROXY", proxy)
        .env("http_proxy", proxy)
        .env("NO_PROXY", "")
        .env("no_proxy", "")
        .env_remove("HTTPS_PROXY")
        .env_remove("https_proxy")
        .env_remove("ALL_PROXY")
        .env_remove("all_proxy")
        .env_remove("CORVID_HTTP_ALLOW")
        .env_remove("CORVID_CONNECTOR_MODE")
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

/// What a person reads from a run: its exit, what it printed, and the
/// lines it wrote to stderr, without the notices that name which engine
/// ran: the native build's progress line and the interpreter's fallback
/// line.
#[derive(Debug, Clone, PartialEq)]
pub struct Said {
    pub succeeded: bool,
    pub printed: String,
    pub lines: Vec<String>,
}

pub fn what_it_said(output: &Output) -> Said {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let lines = stderr
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .filter(|line| !line.contains("running via interpreter") && !line.contains("native binary; later runs reuse it"))
        .map(str::to_string)
        .collect();
    Said { succeeded: output.status.success(), printed: String::from_utf8_lossy(&output.stdout).trim().to_string(), lines }
}

/// The refusal itself: the first line, from "tool `…` failed:" on when a
/// request was refused, without what the engine puts before it. The tool
/// named is `http` for a refused request, `std.http` for a failure the
/// transport raises (a timeout) and the operation's own name for a
/// provider's answer it will not take (`tool `fetch` failed: provider
/// returned HTTP 302`).
pub fn the_refusal(said: &Said) -> Option<String> {
    let first = said.lines.first()?;
    let failed = first.find("tool `").filter(|at| first[*at..].contains("` failed: "));
    Some(match failed {
        Some(at) => first[at..].to_string(),
        None => first.clone(),
    })
}

/// One program run on both engines against one provider.
#[derive(Debug)]
pub struct Both {
    pub interpreted: Said,
    pub built: Said,
    pub sent_by_interpreter: Vec<Received>,
    pub sent_by_built: Vec<Received>,
    pub interpreter_took: std::time::Duration,
    pub built_took: std::time::Duration,
}

/// Run the project on the interpreter, then as a built binary, against
/// `provider`, keeping what each said and sent and how long each took. The
/// first native run of a program includes its build; later runs reuse the
/// binary.
pub fn run_on_both(project: &Path, provider: &Provider, args: &[&str]) -> Both {
    // The first call builds the runtime library a built program links;
    // that build is not part of either run's time.
    corvid_test_paths::linked_test_tools_staticlib();
    provider.take();
    let started = std::time::Instant::now();
    let interpreted = run(project, "interpreter", &provider.proxy, args);
    let interpreter_took = started.elapsed();
    let sent_by_interpreter = provider.take();

    let started = std::time::Instant::now();
    let built = run(project, "native", &provider.proxy, args);
    let built_took = started.elapsed();
    let sent_by_built = provider.take();
    let built_stderr = String::from_utf8_lossy(&built.stderr);
    assert!(!built_stderr.contains("running via interpreter"), "the program ran natively: {built_stderr}");
    Both {
        interpreted: what_it_said(&interpreted),
        built: what_it_said(&built),
        sent_by_interpreter,
        sent_by_built,
        interpreter_took,
        built_took,
    }
}

/// The request lines alone, for comparing and reading.
pub fn lines(sent: &[Received]) -> Vec<String> {
    sent.iter().map(|r| r.line.clone()).collect()
}
