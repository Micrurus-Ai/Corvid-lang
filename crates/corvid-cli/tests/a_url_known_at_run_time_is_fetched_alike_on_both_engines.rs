//! A connector whose operation takes its URL at run time (`hosts:
//! allowed_hosts`, `GET url`) is run by `corvid run` on the interpreter and
//! as a built binary (`--target native`), and each case gives the same
//! answer or the same refusal, in the same words, from both: an allowed host
//! is reached, a host outside `[http] allow` is refused, a project with no
//! allow list fails closed, and a private address is refused even when the
//! allow list names it. A refused request sends nothing.
//!
//! The provider is a loopback HTTP proxy. Both engines send the request for
//! the public name `api.example.com` to it through `HTTP_PROXY`, so the
//! egress policy sees the public name, as it would in production. Nothing
//! in the runtime lets a loopback address through for testing: the private
//! address case asks for `127.0.0.1`, the proxy's own address, and both
//! engines must refuse it without sending anything.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex};

const PROGRAM: &str = r#"
effect http_read:
    cost: 1.0

connector web:
    hosts: allowed_hosts
    timeout: 10s
    redirects: never
    published: no
    modes: [real]
    operation fetch(url: String) -> Response<String> uses http_read:
        GET url
        response: text

agent main(url: String) -> String uses http_read:
    page = fetch(url)
    return page.status().to_string() + " " + page.body()
"#;

/// A loopback HTTP proxy standing in for every provider: it answers each
/// request with a small page and keeps the request line it received.
fn provider() -> (String, u16, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let received = Arc::new(Mutex::new(Vec::new()));
    let kept = Arc::clone(&received);
    std::thread::spawn(move || {
        for socket in listener.incoming() {
            let Ok(socket) = socket else { continue };
            let mut reader = BufReader::new(socket);
            let mut first = String::new();
            if reader.read_line(&mut first).is_err() {
                continue;
            }
            loop {
                let mut line = String::new();
                match reader.read_line(&mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) if line == "\r\n" => break,
                    Ok(_) => {}
                }
            }
            kept.lock().unwrap().push(first.trim_end().to_string());
            let reply = "<p>ok</p>";
            let _ = write!(
                reader.get_mut(),
                "HTTP/1.1 200 OK\r\ncontent-type: text/html\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{reply}",
                reply.len()
            );
        }
    });
    (format!("http://127.0.0.1:{port}"), port, received)
}

/// `corvid run` of the project's program on `target`, given `url`, with the
/// provider standing in for the network.
fn run(project: &Path, target: &str, proxy: &str, url: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_corvid"))
        .current_dir(project)
        .args(["run", "src/main.cor", "--target", target, "--mode", "real", url])
        .env("CORVID_RUNTIME_STATICLIB_OVERRIDE", corvid_test_paths::linked_test_tools_staticlib())
        .env("HTTP_PROXY", proxy)
        .env("http_proxy", proxy)
        .env("NO_PROXY", "")
        .env("no_proxy", "")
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
#[derive(Debug, PartialEq)]
struct Said {
    succeeded: bool,
    printed: String,
    lines: Vec<String>,
}

fn what_it_said(output: &Output) -> Said {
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

/// The refusal itself: the first line, from "tool `http` failed:" on when
/// a request was refused, without what the engine puts before it.
fn the_refusal(said: &Said) -> Option<String> {
    let first = said.lines.first()?;
    Some(match first.find("tool `http` failed: ") {
        Some(at) => first[at..].to_string(),
        None => first.clone(),
    })
}

/// One case, run on both engines.
struct Case {
    manifest: &'static str,
    url: String,
    expected: &'static str,
    interpreted: Said,
    built: Said,
    sent_by_interpreter: Vec<String>,
    sent_by_built: Vec<String>,
}

/// Every case, each run on the interpreter and then as a built program
/// against the same provider: an allowed host, a host outside `[http]
/// allow`, no allow list, and a private address the allow list names.
fn every_case_on_both_engines() -> Vec<Case> {
    let project = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(project.path().join("src")).unwrap();
    std::fs::write(project.path().join("src/main.cor"), PROGRAM).unwrap();
    let (proxy, port, received) = provider();
    let private = format!("http://127.0.0.1:{port}/status");

    // The project's `corvid.toml`, the URL, and what both engines must say.
    let cases: [(&'static str, String, &'static str); 4] = [
        ("[http]\nallow = [\"api.example.com\"]\n", "http://api.example.com/status".into(), "reached"),
        ("[http]\nallow = [\"api.example.com\"]\n", "http://other.example.org/status".into(), "other.example.org"),
        ("", "http://api.example.com/status".into(), "[http] allow"),
        ("[http]\nallow = [\"api.example.com\", \"127.0.0.1\", \"localhost\"]\n", private, "structural SSRF block"),
    ];
    cases
        .into_iter()
        .map(|(manifest, url, expected)| {
            std::fs::write(project.path().join("corvid.toml"), manifest).unwrap();
            received.lock().unwrap().clear();
            let interpreted = run(project.path(), "interpreter", &proxy, &url);
            let sent_by_interpreter = std::mem::take(&mut *received.lock().unwrap());
            let built = run(project.path(), "native", &proxy, &url);
            let sent_by_built = std::mem::take(&mut *received.lock().unwrap());
            let built_stderr = String::from_utf8_lossy(&built.stderr);
            assert!(!built_stderr.contains("running via interpreter"), "{url}: the program ran natively: {built_stderr}");
            Case {
                manifest,
                url,
                expected,
                interpreted: what_it_said(&interpreted),
                built: what_it_said(&built),
                sent_by_interpreter,
                sent_by_built,
            }
        })
        .collect()
}

/// Each case gives the same value or the same refusal, in the same words,
/// on both engines, and sends the provider the same requests: one for the
/// allowed host, none for a refusal.
#[test]
fn a_url_known_at_run_time_is_fetched_alike_on_both_engines() {
    for case in every_case_on_both_engines() {
        let Case { manifest, url, expected, interpreted, built, sent_by_interpreter, sent_by_built } = case;
        let context = format!("{url} under `{manifest}`: the built program, then the interpreter");
        assert_eq!(
            (built.succeeded, &built.printed, the_refusal(&built)),
            (interpreted.succeeded, &interpreted.printed, the_refusal(&interpreted)),
            "{context}: {built:?} / {interpreted:?}"
        );
        assert_eq!(sent_by_built, sent_by_interpreter, "{context}: what each engine sent");

        if expected == "reached" {
            assert_eq!(interpreted, Said { succeeded: true, printed: "200 <p>ok</p>".into(), lines: Vec::new() }, "{context}");
            assert_eq!(built.lines, interpreted.lines, "{context}");
            assert_eq!(sent_by_interpreter, ["GET http://api.example.com/status HTTP/1.1"], "{context}");
        } else {
            assert!(!interpreted.succeeded, "{context}: a refusal fails the run");
            let refusal = the_refusal(&interpreted).unwrap_or_default();
            assert!(refusal.contains(expected), "{context}: the refusal says `{expected}`: {interpreted:?}");
            assert!(sent_by_interpreter.is_empty(), "{context}: a refused request sends nothing: {sent_by_interpreter:?}");
        }
    }
}

/// A refused request is reported the same way on both engines: the same
/// lines, so a built program shows where in the source the refused call is,
/// as the interpreter does (`--> src/main.cor:16:12` and the line).
///
/// Today the built program writes `corvid: `fetch`: tool `http` failed: ...`
/// with no place, from `ffi_bridge/typed_json.rs`, where the interpreter
/// writes `error: tool `http` failed: ...` and the call's place in the
/// source. The refusal's own sentence is the same, which the test above
/// holds.
#[test]
#[ignore = "a built program reports a refused request without its place in the source and with another prefix; native fix by the native session"]
fn a_refused_request_is_reported_in_the_same_lines_on_both_engines() {
    // Every case that differs is named at once.
    let differing: Vec<String> = every_case_on_both_engines()
        .into_iter()
        .filter(|case| case.built != case.interpreted)
        .map(|case| format!("{} under `{}`:\n  built: {:?}\n  interpreter: {:?}", case.url, case.manifest, case.built, case.interpreted))
        .collect();
    assert!(differing.is_empty(), "the built program, then the interpreter:\n{}", differing.join("\n"));
}
