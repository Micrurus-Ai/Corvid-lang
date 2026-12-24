//! A durable job runs with what its project's `corvid.toml` declares, as
//! `corvid run` and `corvid serve` do (readiness item 347). The worker of
//! `corvid jobs run` and `corvid schedule run` once built its runtime by
//! hand with only the file root and the HTTP allowlist, so a job's MCP call
//! was refused as "not configured" and a prompt that chooses its model by
//! capability could not see the project's model catalog.
//!
//! - A trusted MCP server's call answers a job what it answers `corvid run`.
//! - An untrusted server's call in a job is refused, with the sentence that
//!   names the server and how to loosen it: a job has no person to ask, so
//!   it never waits on the worker's terminal.
//! - A prompt that `requires:` a capability is answered by the model the
//!   project's catalog declares with it.
//!
//! The outside server is a real local stdio MCP server, `corvid mcp serve`,
//! whose `explain` tool answers what a diagnostic code means.

use corvid_runtime::queue::{DurableQueueRuntime, QueueJobStatus};
use serde_json::json;
use sha2::Digest;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

const PROGRAM: &str = r#"import "./mcp/explainer" as explainer
import "./mcp/reviewed" as reviewed

agent told(answer: Result<String, String>) -> String:
    return match answer:
        Ok(text) -> text
        Err(why) -> "refused: " + why

agent main() -> String:
    return told(explainer.explain("E0208"))

agent explain_trusted(code: String) -> String:
    return told(explainer.explain(code))

agent explain_untrusted(code: String) -> String:
    return told(reviewed.explain(code))
"#;

/// The program the outside MCP server answers about; `explain` does not
/// read it, but `corvid mcp serve` needs a project.
const ANSWERED: &str = "agent main() -> Int:\n    return 1\n";

fn corvid() -> Command {
    Command::new(env!("CARGO_BIN_EXE_corvid"))
}

fn said(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

/// `corvid add mcp <name>` in `project`, for a `corvid mcp serve` of
/// `answered`.
fn add_mcp(project: &Path, name: &str, answered: &Path, trusted: bool) {
    let mut add = corvid();
    add.current_dir(project).args(["add", "mcp", name]);
    for part in [env!("CARGO_BIN_EXE_corvid"), "mcp", "serve", &answered.display().to_string()] {
        add.arg("--cmd").arg(part);
    }
    if trusted {
        add.arg("--trusted");
    }
    let out = add.output().unwrap();
    assert!(out.status.success(), "corvid add mcp {name}: {}", said(&out));
}

fn queue(project: &Path) -> DurableQueueRuntime {
    DurableQueueRuntime::open(&project.join("jobs.sqlite")).expect("queue")
}

/// The fingerprint a job records for a `String` result: the hash of its
/// public JSON.
fn fingerprint_of(text: &str) -> String {
    format!("sha256:{:x}", sha2::Sha256::digest(serde_json::to_string(text).unwrap().as_bytes()))
}

/// `corvid jobs run` over the project's queue, with its standard input held
/// open and never written: a worker that asked its terminal would wait on
/// it until it is killed, and the test fails saying so.
fn work(project: &Path, envs: &[(&str, &std::ffi::OsStr)]) -> Output {
    let mut command = corvid();
    command
        .current_dir(project)
        .args(["jobs", "run", "--state", "jobs.sqlite", "--source", "src/main.cor", "--workers", "1", "--max-runtime-ms", "4000"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (name, value) in envs {
        command.env(name, value);
    }
    let mut child = command.spawn().expect("corvid runs");
    let _terminal = child.stdin.take();
    let started = Instant::now();
    loop {
        if child.try_wait().unwrap().is_some() {
            break;
        }
        if started.elapsed() > Duration::from_secs(90) {
            let _ = child.kill();
            let output = child.wait_with_output().unwrap();
            panic!("the worker never finished: it waits on its terminal. {}", said(&output));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    child.wait_with_output().unwrap()
}

#[test]
fn a_jobs_mcp_calls_answer_as_a_run_does_and_an_untrusted_one_is_refused_by_name() {
    jobs_mcp_calls_answer_as_a_run_does(PROGRAM, "", &[]);
}

/// The same jobs, calling `mcp_call` itself, since a module `corvid add
/// mcp` writes builds its arguments with the JSON builder, which native
/// code does not run yet (readiness item 318). They run on the interpreter
/// and then as the program's compiled job runner (`[jobs] run = "native"`),
/// each with `CORVID_APPROVE_AUTO=1` in the worker's environment, and
/// answer alike. The compiled runner inherits that environment, and before
/// it read the variable and approved the untrusted call with nobody
/// deciding (readiness item 316). A job's approvals are refused on both
/// tiers, whatever the environment says.
#[test]
fn a_jobs_mcp_calls_answer_alike_on_both_tiers_and_the_environment_approves_nothing() {
    let auto: &[(&str, &std::ffi::OsStr)] = &[("CORVID_APPROVE_AUTO", "1".as_ref())];
    jobs_mcp_calls_answer_as_a_run_does(CALLS, "", auto);
    let staticlib = corvid_test_paths::linked_test_tools_staticlib();
    jobs_mcp_calls_answer_as_a_run_does(
        CALLS,
        "[jobs]\nrun = \"native\"\n",
        &[auto[0], ("CORVID_RUNTIME_STATICLIB_OVERRIDE", staticlib.as_os_str())],
    );
}

/// [`PROGRAM`]'s agents, calling the servers through `mcp_call`.
const CALLS: &str = r#"import "std:mcp" use mcp_call

agent told(answer: Result<String, String>) -> String:
    return match answer:
        Ok(text) -> text
        Err(why) -> "refused: " + why

agent main() -> String:
    return told(mcp_call("explainer", "explain", "{\"code\": \"E0208\"}"))

agent explain_trusted(code: String) -> String:
    return told(mcp_call("explainer", "explain", "{\"code\": \"" + code + "\"}"))

agent explain_untrusted(code: String) -> String:
    return told(mcp_call("reviewed", "explain", "{\"code\": \"" + code + "\"}"))
"#;

/// A project running `program`, with a trusted and an untrusted MCP server,
/// whose `corvid.toml` starts with `settings`: `corvid run` answers from the
/// trusted one, and a worker run with `envs` answers a job what the run
/// answered and refuses the untrusted server's call by name.
fn jobs_mcp_calls_answer_as_a_run_does(program: &str, settings: &str, envs: &[(&str, &std::ffi::OsStr)]) {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("app");
    std::fs::create_dir_all(project.join("src")).unwrap();
    std::fs::write(project.join("corvid.toml"), settings).unwrap();
    let answered = dir.path().join("answered.cor");
    std::fs::write(&answered, ANSWERED).unwrap();
    add_mcp(&project, "explainer", &answered, true);
    add_mcp(&project, "reviewed", &answered, false);
    let source = project.join("src").join("main.cor");
    std::fs::write(&source, program).unwrap();

    // `corvid run`: the trusted server answers.
    // The interpreter's answer is the one each tier's job must give.
    let ran = corvid().args(["run", "--target", "interpreter"]).arg(&source).current_dir(&project).stdin(Stdio::null()).output().unwrap();
    assert!(ran.status.success(), "corvid run: {}", said(&ran));
    let ran_stdout = String::from_utf8_lossy(&ran.stdout).to_string();
    let answer = ran_stdout.strip_suffix('\n').unwrap_or(&ran_stdout).to_string();
    assert!(answer.contains("E0208") && !answer.starts_with("refused"), "{answer}");

    let trusted = queue(&project).enqueue("explain_trusted", json!(["E0208"]), 0, 0.0, None, None).unwrap();
    let untrusted = queue(&project).enqueue("explain_untrusted", json!(["E0208"]), 0, 0.0, None, None).unwrap();
    let worked = work(&project, envs);
    assert!(worked.status.success(), "corvid jobs run: {}", said(&worked));

    // A trusted server's call answers the job what it answered the run.
    let done = queue(&project).get(&trusted.id).unwrap().unwrap();
    assert_eq!(done.status, QueueJobStatus::Succeeded, "{done:?}\n{}", said(&worked));
    assert_eq!(
        done.output_fingerprint.as_deref(),
        Some(fingerprint_of(&answer).as_str()),
        "the job's MCP call answers what `corvid run`'s answered: {answer}\n{}",
        said(&worked)
    );

    // An untrusted server's call is refused, by name, with how to loosen it,
    // and nobody was asked on the worker's terminal.
    let refused = queue(&project).get(&untrusted.id).unwrap().unwrap();
    assert_eq!(refused.status, QueueJobStatus::Succeeded, "{refused:?}\n{}", said(&worked));
    let sentence = "refused: approval denied for MCP call `explain` on untrusted server `reviewed` (mark it trust = \"autonomous\" in corvid.toml to skip approval)";
    assert_eq!(refused.output_fingerprint.as_deref(), Some(fingerprint_of(sentence).as_str()), "{}", said(&worked));
    assert!(!said(&worked).contains("approval requested"), "a job never asks the worker's terminal: {}", said(&worked));
}

const CHOOSES: &str = r#"prompt answer(q: String) -> String:
    requires: expert
    "Answer {q}."

agent ask(q: String) -> String:
    return answer(q)
"#;

#[test]
fn a_jobs_prompt_chooses_its_model_from_the_projects_catalog() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("app");
    std::fs::create_dir_all(project.join("src")).unwrap();
    std::fs::write(project.join("src").join("main.cor"), CHOOSES).unwrap();
    std::fs::write(project.join("corvid.toml"), "[llm.models.catalog_expert]\ncapability = \"expert\"\n").unwrap();
    let requests = dir.path().join("requests.jsonl");

    let job = queue(&project).enqueue("ask", json!(["why"]), 0, 0.0, None, None).unwrap();
    let worked = work(
        &project,
        &[
            ("CORVID_TEST_MOCK_LLM", "1".as_ref()),
            ("CORVID_TEST_MOCK_LLM_RESPONSE", "because".as_ref()),
            ("CORVID_TEST_MOCK_LLM_REQUESTS", requests.as_os_str()),
        ],
    );
    assert!(worked.status.success(), "corvid jobs run: {}", said(&worked));
    let done = queue(&project).get(&job.id).unwrap().unwrap();
    assert_eq!(done.status, QueueJobStatus::Succeeded, "{done:?}\n{}", said(&worked));
    assert_eq!(done.output_fingerprint.as_deref(), Some(fingerprint_of("because").as_str()), "{}", said(&worked));
    let sent = std::fs::read_to_string(&requests).unwrap_or_default();
    let models: Vec<String> = sent
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter_map(|request| request["model"].as_str().map(str::to_string))
        .collect();
    assert_eq!(models, vec!["catalog_expert".to_string()], "the catalog's model was asked: {sent}");
}
