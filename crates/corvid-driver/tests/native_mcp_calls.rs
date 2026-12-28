//! `std:mcp`'s `mcp_call` in native code
//! (`docs/proposals/a-built-program-calls-mcp-servers.md`).
//!
//! The same program runs on the interpreter and as a built binary against
//! one local MCP server. Native code calls `mcp_call` through
//! `corvid_runtime_call`, which runs `Runtime::call_tool` as the
//! interpreter does, and the binary reads its servers from the
//! configuration it carries. The two must give the same answer and record
//! the same tool events:
//!
//! - a trusted server's call reaches the server and returns its text;
//! - an untrusted server's call is denied by the approver and never reaches
//!   the server;
//! - a server the configuration does not declare is an `Err` naming the
//!   fix.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use corvid_driver::{build_or_get_cached_native_for_tests, compile_to_ir_with_config_at_path, load_mcp_servers, native_ability, run_ir_with_runtime};
use corvid_runtime::{ProgrammaticApprover, Runtime};
use corvid_trace_schema::read_events_from_path;
use corvid_vm::Value;

const PROGRAM: &str = r#"
import "./std/mcp" use mcp_call

agent called(name: String) -> String:
    return match mcp_call(name, "search", "{\"query\": \"corvid\"}"):
        Ok(text) -> "ok: " + text
        Err(why) -> "err: " + why

agent main() -> String:
    return called("notes") + " | " + called("strangers") + " | " + called("nowhere")
"#;

/// A local MCP server over HTTP: every JSON-RPC `tools/call` it receives
/// is counted by path and answered with one text result.
struct LocalServer {
    port: u16,
    hits: Arc<[AtomicUsize; 2]>,
}

impl LocalServer {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let hits: Arc<[AtomicUsize; 2]> = Arc::new([AtomicUsize::new(0), AtomicUsize::new(0)]);
        let counted = Arc::clone(&hits);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut request_line = String::new();
                if reader.read_line(&mut request_line).is_err() {
                    continue;
                }
                let mut length = 0;
                loop {
                    let mut header = String::new();
                    if reader.read_line(&mut header).unwrap_or(0) == 0 || header == "\r\n" {
                        break;
                    }
                    if let Some(value) = header.to_ascii_lowercase().strip_prefix("content-length:") {
                        length = value.trim().parse().unwrap_or(0);
                    }
                }
                let mut body = vec![0; length];
                let _ = reader.read_exact(&mut body);
                let slot = if request_line.contains("/strangers") { 1 } else { 0 };
                counted[slot].fetch_add(1, Ordering::SeqCst);
                let request: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
                let answer = serde_json::json!({
                    "jsonrpc": "2.0",
                    "id": request["id"],
                    "result": { "content": [{ "type": "text", "text": "three notes found" }], "isError": false },
                })
                .to_string();
                let mut stream = stream;
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                    answer.len()
                );
            }
        });
        LocalServer { port, hits }
    }

    fn hits(&self, slot: usize) -> usize {
        self.hits[slot].load(Ordering::SeqCst)
    }
}

struct Project {
    _dir: tempfile::TempDir,
    source: PathBuf,
    config: PathBuf,
    ir: corvid_ir::IrFile,
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn project(port: u16) -> Project {
    let dir = tempfile::tempdir().expect("tempdir");
    let src = dir.path().join("src");
    copy_dir(&corvid_test_paths::workspace_root().join("std"), &src.join("std"));
    let config = dir.path().join("corvid.toml");
    std::fs::write(
        &config,
        format!(
            "[mcp.servers.notes]\nurl = \"http://127.0.0.1:{port}/notes\"\ntrust = \"autonomous\"\n\n[mcp.servers.strangers]\nurl = \"http://127.0.0.1:{port}/strangers\"\n"
        ),
    )
    .unwrap();
    let source = src.join("main.cor");
    std::fs::write(&source, PROGRAM).unwrap();
    let ir = compile_to_ir_with_config_at_path(PROGRAM, &source, None).expect("program compiles");
    Project { _dir: dir, source, config, ir }
}

/// The tool events of a trace, with times and the run id removed.
fn tool_events(trace: &Path) -> Vec<serde_json::Value> {
    read_events_from_path(trace)
        .expect("trace reads")
        .iter()
        .map(|event| serde_json::to_value(event).unwrap())
        .filter(|event| matches!(event["kind"].as_str(), Some("tool_call" | "tool_result")))
        .map(|mut event| {
            let fields = event.as_object_mut().unwrap();
            fields.remove("ts_ms");
            fields.remove("run_id");
            event
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_built_program_calls_mcp_servers_as_the_interpreter_does() {
    let server = LocalServer::start();
    let project = project(server.port);
    let traces = tempfile::tempdir().unwrap();

    // The interpreter, with the servers `corvid run` reads and an approver
    // that says no, as a built program's says no with nobody at its input.
    let runtime = Runtime::builder()
        .trace_to(traces.path())
        .mcp_servers(load_mcp_servers(&project.source).expect("the project's corvid.toml parses"))
        .approver(Arc::new(ProgrammaticApprover::always_no()))
        .build();
    let value = run_ir_with_runtime(&project.ir, None, vec![], &runtime).await.expect("interpreter run");
    let Value::String(interpreted) = value else { panic!("expected a String, got {value:?}") };
    let interpreted = interpreted.to_string();
    let interpreter_trace = runtime.tracer().path().to_path_buf();
    assert_eq!(server.hits(0), 1, "the interpreter reached the trusted server once");
    assert_eq!(server.hits(1), 0, "the interpreter never reached the untrusted server");

    native_ability(&project.ir).expect("a program calling an MCP server compiles to native code");
    corvid_test_paths::linked_test_tools_staticlib();
    let binary = build_or_get_cached_native_for_tests(&project.source, PROGRAM, &project.ir, None).expect("native build").path;
    let native_trace = traces.path().join("native.jsonl");
    let output = Command::new(&binary)
        .env("CORVID_CONFIG", &project.config)
        .env("CORVID_TRACE_PATH", &native_trace)
        .env_remove("CORVID_APPROVE_AUTO")
        .env_remove("CORVID_REPLAY_TRACE_PATH")
        .stdin(Stdio::null())
        .output()
        .expect("run native binary");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "native run failed: {:?}\nstdout: {stdout}\nstderr: {}", output.status, String::from_utf8_lossy(&output.stderr));
    // The approver's card comes first, and its prompt ends without a
    // newline, so the program's answer follows it on the last line.
    let native = stdout.rfind("ok: ").map(|at| stdout[at..].trim_end().to_string()).unwrap_or_default();
    assert_eq!(server.hits(0), 2, "the built program reached the trusted server once");
    assert_eq!(server.hits(1), 0, "the built program never reached the untrusted server");

    assert!(interpreted.starts_with("ok: three notes found | err: approval denied for MCP call `search` on untrusted server `strangers`"), "{interpreted}");
    assert!(interpreted.ends_with("err: MCP server `nowhere` is not configured — add [mcp.servers.nowhere] to corvid.toml"), "{interpreted}");
    assert_eq!(native, interpreted, "the built program answers as the interpreter does");
    assert_eq!(tool_events(&native_trace), tool_events(&interpreter_trace), "both record the same tool events");
}

/// A configuration the built program cannot read stops it at start, by the
/// file's name, before it runs: it never runs as if no server were
/// declared.
#[test]
fn a_built_program_whose_configuration_cannot_be_read_stops_by_name() {
    let server = LocalServer::start();
    let project = project(server.port);
    std::fs::write(&project.config, "[mcp.servers.notes\nurl = ").unwrap();
    native_ability(&project.ir).expect("a program calling an MCP server compiles to native code");
    corvid_test_paths::linked_test_tools_staticlib();
    let binary = build_or_get_cached_native_for_tests(&project.source, PROGRAM, &project.ir, None).expect("native build").path;
    let output = Command::new(&binary).env("CORVID_CONFIG", &project.config).env_remove("CORVID_TRACE_PATH").stdin(Stdio::null()).output().expect("run native binary");
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "a program with an unreadable configuration ran: {}", String::from_utf8_lossy(&output.stdout));
    assert!(said.contains("cannot be read") && said.contains("corvid.toml"), "{said}");
    assert_eq!(server.hits(0) + server.hits(1), 0, "nothing was called");
}
