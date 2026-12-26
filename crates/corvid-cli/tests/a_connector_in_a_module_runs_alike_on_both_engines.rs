//! A connector declared in an imported module runs, on the interpreter and
//! as a built binary, as one in the root file does: a module that declares
//! a `connector` and a `public agent` calling its operation is imported,
//! and `corvid run` reaches the provider with the same request and gives
//! the same value on both engines.
//!
//! Before, the module's connector never reached the program that runs: the
//! interpreter stopped at the call with "no handler registered for tool
//! `fetch`" and `corvid build` refused it as a tool call needing
//! `--with-tools-lib`.
//!
//! The provider is a loopback HTTP proxy, reached through `HTTP_PROXY` for
//! the public name `api.example.com`, as in
//! `a_url_known_at_run_time_is_fetched_alike_on_both_engines.rs`.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex};

const MAIN: &str = r#"import "./web" use read

agent main(url: String) -> String:
    return read(url)
"#;

const WEB: &str = r#"effect http_read:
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

public agent read(url: String) -> String uses http_read:
    page = fetch(url)
    return page.status().to_string() + " " + page.body()
"#;

/// A loopback HTTP proxy standing in for the provider: it answers each
/// request with a small page and keeps the request line it received.
fn provider() -> (String, Arc<Mutex<Vec<String>>>) {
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
    (format!("http://127.0.0.1:{port}"), received)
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

fn said(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

#[test]
fn a_connector_declared_in_a_module_reaches_its_provider_alike_on_both_engines() {
    let project = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(project.path().join("src")).unwrap();
    std::fs::write(project.path().join("src/main.cor"), MAIN).unwrap();
    std::fs::write(project.path().join("src/web.cor"), WEB).unwrap();
    std::fs::write(project.path().join("corvid.toml"), "[http]\nallow = [\"api.example.com\"]\n").unwrap();
    let (proxy, received) = provider();
    let url = "http://api.example.com/status";

    let interpreted = run(project.path(), "interpreter", &proxy, url);
    let sent_by_interpreter = std::mem::take(&mut *received.lock().unwrap());
    assert!(interpreted.status.success(), "the interpreter runs the module's connector: {}", said(&interpreted));
    assert_eq!(String::from_utf8_lossy(&interpreted.stdout).trim(), "200 <p>ok</p>");
    assert_eq!(sent_by_interpreter, ["GET http://api.example.com/status HTTP/1.1"]);

    let built = run(project.path(), "native", &proxy, url);
    let sent_by_built = std::mem::take(&mut *received.lock().unwrap());
    let built_said = said(&built);
    assert!(built.status.success(), "the built program runs the module's connector: {built_said}");
    assert!(!built_said.contains("running via interpreter"), "the program ran natively: {built_said}");
    assert_eq!(String::from_utf8_lossy(&built.stdout).trim(), String::from_utf8_lossy(&interpreted.stdout).trim());
    assert_eq!(sent_by_built, sent_by_interpreter, "both engines send the provider the same request");
}
