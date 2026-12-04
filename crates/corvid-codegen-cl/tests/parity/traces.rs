//! A compiled binary records its runs where its program's `traces:` says
//! (lineage L5), as `corvid serve` does, never into the directory it was
//! started in by default.

use super::{ir_of, test_tools_lib_path};
use corvid_codegen_cl::build_native_to_disk;
use std::path::Path;

/// Build `src` and run the binary with `cwd` as its working directory and
/// no operator override of where traces go.
fn run_in(src: &str, cwd: &Path, build: &Path) -> std::process::Output {
    let ir = ir_of(src);
    let binary = build_native_to_disk(&ir, "corvid_traces_test", &build.join("prog"), &[test_tools_lib_path().as_path()])
        .expect("compile + link");
    let mut command = crate::native_command(binary);
    command.current_dir(cwd).env_remove("CORVID_TRACE_PATH").env_remove("CORVID_TRACE_DISABLE");
    command.output().expect("run compiled binary")
}

fn traces_in(dir: &Path) -> Vec<std::path::PathBuf> {
    std::fs::read_dir(dir)
        .map(|entries| entries.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "jsonl")).collect())
        .unwrap_or_default()
}

const CALL: &str = "tool greet_string(name: String) -> String\n\nagent main() -> String:\n    return greet_string(\"ada\")\n";

#[test]
fn a_traces_block_records_the_run_under_its_location() {
    let build = tempfile::tempdir().unwrap();
    let cwd = tempfile::tempdir().unwrap();
    let runs = build.path().join("runs");
    let src = format!("traces:\n    location: \"{}\"\n    keep: 24 hours\n\n{CALL}", runs.display().to_string().replace('\\', "/"));
    let output = run_in(&src, cwd.path(), build.path());
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(traces_in(&runs).len(), 1, "one run under the declared location");
    assert!(!cwd.path().join("target").exists(), "nothing written where the binary was started");
}

#[test]
fn no_declaration_and_traces_none_record_nothing() {
    for src in [CALL.to_string(), format!("traces: none\n\n{CALL}")] {
        let build = tempfile::tempdir().unwrap();
        let cwd = tempfile::tempdir().unwrap();
        let output = run_in(&src, cwd.path(), build.path());
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        assert!(!cwd.path().join("target").exists(), "no trace in the working directory: {src}");
    }
}

#[test]
fn a_location_that_names_an_unset_variable_stops_the_binary_by_name() {
    let build = tempfile::tempdir().unwrap();
    let cwd = tempfile::tempdir().unwrap();
    let src = format!("traces:\n    location: env(\"CORVID_TEST_L5_UNSET_DIR\")\n    keep: 24 hours\n\n{CALL}");
    let output = run_in(&src, cwd.path(), build.path());
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("CORVID_TEST_L5_UNSET_DIR"), "{stderr}");
}

/// A compiled run nests its steps under the agents that took them, as the
/// interpreted run does (native agent nesting NN-1): the same
/// `AgentStarted` and `AgentFinished` events, in the same order, a helper
/// that records nothing left out, and an agent an outage ends marked so.
#[test]
fn a_native_run_nests_its_steps_under_the_same_agents_as_the_interpreter() {
    let src = "\
tool greet_string(name: String) -> String
tool echo_string(s: String) -> Int

agent pure_helper(n: Int) -> Int:
    return n + 1

agent inner(name: String) -> String:
    return greet_string(name)

agent failing() -> Int:
    return echo_string(\"x\")

agent main() -> String:
    n = pure_helper(1)
    caught = try failing() else 0
    return inner(\"ada\") + n.to_string() + caught.to_string()
";
    let ir = ir_of(src);
    let agents = |path: &Path| -> Vec<String> {
        corvid_trace_schema::read_events_from_path(path)
            .unwrap()
            .into_iter()
            .filter_map(|event| match event {
                corvid_trace_schema::TraceEvent::AgentStarted { agent, .. } => Some(format!("start {agent}")),
                corvid_trace_schema::TraceEvent::AgentFinished { agent, ok, .. } => Some(format!("end {agent} {ok}")),
                corvid_trace_schema::TraceEvent::ToolCall { tool, .. } => Some(format!("tool {tool}")),
                _ => None,
            })
            .collect()
    };

    let dir = tempfile::tempdir().unwrap();
    let interpreted_trace = dir.path().join("interpreted.jsonl");
    let runtime = corvid_runtime::Runtime::builder()
        .tool("greet_string", |args| async move { Ok(serde_json::json!(format!("hi {}", args[0].as_str().unwrap_or_default()))) })
        .tool("echo_string", |args| async move { Ok(args[0].clone()) })
        .tracer(corvid_runtime::tracing::Tracer::open_path(&interpreted_trace, "run-interpreted"))
        .build();
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async { corvid_vm::run_agent(&ir, "main", vec![], &runtime).await })
        .expect("interpreter run");

    let native_trace = dir.path().join("native.jsonl");
    let binary = build_native_to_disk(&ir, "corvid_nesting_test", &dir.path().join("prog"), &[test_tools_lib_path().as_path()])
        .expect("compile + link");
    let output = crate::native_command(binary).env("CORVID_TRACE_PATH", &native_trace).output().expect("run");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));

    let expected = agents(&interpreted_trace);
    assert!(expected.contains(&"start inner".to_string()) && !expected.iter().any(|e| e.contains("pure_helper")), "{expected:?}");
    assert!(expected.contains(&"end failing false".to_string()), "{expected:?}");
    assert_eq!(agents(&native_trace), expected);
}

/// Each `parallel:` arm of a compiled run nests its steps under its own
/// agents, as the interpreted run's arms do (native agent nesting NN-2).
#[test]
fn parallel_arms_nest_their_steps_under_their_own_agents_on_both_tiers() {
    let src = "\
tool greet_string(name: String) -> String

agent hello(name: String) -> String:
    return greet_string(name)

agent wrapped(name: String) -> String:
    return hello(name) + \"!\"

agent main() -> String:
    parallel:
        a = hello(\"ada\")
        b = wrapped(\"bo\")
    return a + b
";
    let ir = ir_of(src);
    let agents = |path: &Path| -> Vec<String> {
        corvid_trace_schema::read_events_from_path(path)
            .unwrap()
            .into_iter()
            .filter_map(|event| match event {
                corvid_trace_schema::TraceEvent::AgentStarted { agent, .. } => Some(format!("start {agent}")),
                corvid_trace_schema::TraceEvent::AgentFinished { agent, ok, .. } => Some(format!("end {agent} {ok}")),
                corvid_trace_schema::TraceEvent::ToolCall { tool, .. } => Some(format!("tool {tool}")),
                _ => None,
            })
            .collect()
    };

    let dir = tempfile::tempdir().unwrap();
    let interpreted_trace = dir.path().join("interpreted.jsonl");
    let runtime = corvid_runtime::Runtime::builder()
        .tool("greet_string", |args| async move { Ok(serde_json::json!(format!("hi {}", args[0].as_str().unwrap_or_default()))) })
        .tracer(corvid_runtime::tracing::Tracer::open_path(&interpreted_trace, "run-interpreted"))
        .build();
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async { corvid_vm::run_agent(&ir, "main", vec![], &runtime).await })
        .expect("interpreter run");

    let native_trace = dir.path().join("native.jsonl");
    let binary = build_native_to_disk(&ir, "corvid_arm_nesting_test", &dir.path().join("prog"), &[test_tools_lib_path().as_path()])
        .expect("compile + link");
    let output = crate::native_command(binary).env("CORVID_TRACE_PATH", &native_trace).output().expect("run");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));

    let expected = agents(&interpreted_trace);
    assert!(expected.contains(&"start wrapped".to_string()) && expected.contains(&"start hello".to_string()), "{expected:?}");
    assert_eq!(agents(&native_trace), expected);
}

/// A local OTLP/HTTP collector: answers every POST with 200 and sends the
/// request line and body of each to the receiver.
fn collector() -> (u16, std::sync::mpsc::Receiver<(String, String)>) {
    use std::io::{BufRead, Read, Write};
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let (seen, received) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut reader = std::io::BufReader::new(stream.try_clone().unwrap());
            let mut request_line = String::new();
            let _ = reader.read_line(&mut request_line);
            let mut length = 0usize;
            // The request line, then each header lower-cased, one a line.
            let mut head = request_line.trim().to_string();
            loop {
                let mut header = String::new();
                if reader.read_line(&mut header).unwrap_or(0) == 0 || header == "\r\n" {
                    break;
                }
                head.push('\n');
                head.push_str(header.trim().to_ascii_lowercase().as_str());
                if let Some(value) = header.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap_or(0);
                }
            }
            let mut body = vec![0u8; length];
            let _ = reader.read_exact(&mut body);
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}");
            let _ = seen.send((head, String::from_utf8_lossy(&body).into_owned()));
        }
    });
    (port, received)
}

/// A compiled program whose `traces:` block declares `export:` sends its
/// run to the collector when it ends (lineage L4), and one whose collector
/// variable is not set does not run, naming the variable.
#[test]
fn a_compiled_run_is_sent_to_the_declared_collector_and_an_unset_one_is_refused() {
    let build = tempfile::tempdir().unwrap();
    let cwd = tempfile::tempdir().unwrap();
    let runs = build.path().join("runs");
    let src = format!(
        "traces:\n    location: \"{}\"\n    keep: 24 hours\n    export: otlp(env(\"CORVID_TEST_L4_COLLECTOR\"))\n\n{CALL}",
        runs.display().to_string().replace('\\', "/")
    );
    let ir = ir_of(&src);
    let binary = build_native_to_disk(&ir, "corvid_export_test", &build.path().join("prog"), &[test_tools_lib_path().as_path()])
        .expect("compile + link");

    let (port, received) = collector();
    let output = crate::native_command(&binary)
        .current_dir(cwd.path())
        .env_remove("CORVID_TRACE_PATH")
        .env("CORVID_TEST_L4_COLLECTOR", format!("http://127.0.0.1:{port}"))
        .output()
        .expect("run");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let (line, body) = received.recv_timeout(std::time::Duration::from_secs(30)).expect("the collector receives the run");
    assert!(line.starts_with("POST /v1/traces"), "{line}");
    assert!(body.contains("greet_string"), "the exported run holds its tool call: {body}");

    let output = crate::native_command(&binary)
        .current_dir(cwd.path())
        .env_remove("CORVID_TRACE_PATH")
        .env_remove("CORVID_TEST_L4_COLLECTOR")
        .output()
        .expect("run");
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("CORVID_TEST_L4_COLLECTOR"));
}

/// Collector credentials CC-2: a compiled program sends the credential its
/// `export:` names, from the secret store, in its header; with the secret
/// unset it does not run, naming the secret.
#[test]
fn a_compiled_run_sends_the_collector_credential_and_a_missing_secret_is_refused() {
    let build = tempfile::tempdir().unwrap();
    let cwd = tempfile::tempdir().unwrap();
    let runs = build.path().join("runs");
    let src = format!(
        "traces:\n    location: \"{}\"\n    keep: 24 hours\n    export: otlp(env(\"CORVID_TEST_CC_COLLECTOR\"), auth: bearer(secret(\"CORVID_TEST_CC_TOKEN\")))\n\n{CALL}",
        runs.display().to_string().replace('\\', "/")
    );
    let ir = ir_of(&src);
    let binary = build_native_to_disk(&ir, "corvid_export_auth_test", &build.path().join("prog"), &[test_tools_lib_path().as_path()])
        .expect("compile + link");

    let (port, received) = collector();
    let output = crate::native_command(&binary)
        .current_dir(cwd.path())
        .env_remove("CORVID_TRACE_PATH")
        .env("CORVID_TEST_CC_COLLECTOR", format!("http://127.0.0.1:{port}"))
        .env("CORVID_TEST_CC_TOKEN", "token-5678")
        .output()
        .expect("run");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let (head, _) = received.recv_timeout(std::time::Duration::from_secs(30)).expect("the collector receives the run");
    assert!(head.lines().any(|line| line == "authorization: bearer token-5678"), "{head}");
    assert!(!String::from_utf8_lossy(&output.stderr).contains("token-5678"), "the value is never printed");

    let output = crate::native_command(&binary)
        .current_dir(cwd.path())
        .env_remove("CORVID_TRACE_PATH")
        .env("CORVID_TEST_CC_COLLECTOR", format!("http://127.0.0.1:{port}"))
        .env_remove("CORVID_TEST_CC_TOKEN")
        .output()
        .expect("run");
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("CORVID_TEST_CC_TOKEN"));
}
