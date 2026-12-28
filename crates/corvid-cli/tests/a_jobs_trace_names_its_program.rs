//! A durable job of a `@replayable` agent is recorded in its own trace,
//! `target/trace/jobs/<job id>.jsonl`, whose header names the program it is
//! a run of, so `corvid replay <trace>` runs it again without being told
//! where the program is (readiness item 359). The same job is worked on the
//! interpreter and as the program's compiled job runner (`[jobs] run =
//! "native"`), and each tier's trace names the program alike and replays.
//!
//! Before, an interpreter job's trace named no program, so its replay asked
//! for `--source`, and a compiled job runner wrote no trace at all unless
//! the program declared `traces:`.

use corvid_runtime::queue::{DurableQueueRuntime, QueueJobStatus};
use serde_json::json;
use std::path::Path;
use std::process::{Command, Output, Stdio};

const PROGRAM: &str = r#"prompt answer(q: String) -> String:
    "Answer {q}."

@replayable
agent ask(q: String) -> String:
    return answer(q)
"#;

fn corvid() -> Command {
    Command::new(env!("CARGO_BIN_EXE_corvid"))
}

fn said(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

const MOCK: [(&str, &str); 3] =
    [("CORVID_TEST_MOCK_LLM", "1"), ("CORVID_TEST_MOCK_LLM_RESPONSE", "because"), ("CORVID_MODEL", "mock-model")];

/// A project of [`PROGRAM`] whose `corvid.toml` is `settings`, one job of
/// `ask` worked in it, and the trace that job wrote.
fn worked_trace(settings: &str, envs: &[(&str, &std::ffi::OsStr)]) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("app");
    std::fs::create_dir_all(project.join("src")).unwrap();
    std::fs::write(project.join("src").join("main.cor"), PROGRAM).unwrap();
    std::fs::write(project.join("corvid.toml"), settings).unwrap();
    let queue = DurableQueueRuntime::open(&project.join("jobs.sqlite")).expect("queue");
    let job = queue.enqueue("ask", json!(["why"]), 0, 0.0, None, None).unwrap();
    drop(queue);

    let mut work = corvid();
    work.current_dir(&project)
        .args(["jobs", "run", "--for-tests", "--state", "jobs.sqlite", "--source", "src/main.cor", "--workers", "1", "--max-runtime-ms", "4000"])
        .stdin(Stdio::null());
    for (name, value) in MOCK {
        work.env(name, value);
    }
    for (name, value) in envs {
        work.env(name, value);
    }
    let worked = work.output().unwrap();
    assert!(worked.status.success(), "corvid jobs run: {}", said(&worked));
    let done = DurableQueueRuntime::open(&project.join("jobs.sqlite")).unwrap().get(&job.id).unwrap().unwrap();
    assert_eq!(done.status, QueueJobStatus::Succeeded, "{done:?}\n{}", said(&worked));

    let trace = project.join("target").join("trace").join("jobs").join(format!("{}.jsonl", job.id));
    assert!(trace.is_file(), "the job's trace is at {}: {}", trace.display(), said(&worked));
    (dir, trace)
}

/// The program the trace's header names.
fn named_source(trace: &Path) -> Option<String> {
    let text = std::fs::read_to_string(trace).unwrap();
    text.lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .find_map(|event| event.get("source_path").and_then(|source| source.as_str()).map(str::to_string))
}

/// `corvid replay <trace>`, from somewhere else, told nothing more.
fn replays(trace: &Path) {
    let elsewhere = tempfile::tempdir().unwrap();
    let mut replay = corvid();
    replay.current_dir(elsewhere.path()).arg("replay").arg(trace).stdin(Stdio::null());
    for (name, value) in MOCK {
        replay.env(name, value);
    }
    let replayed = replay.output().unwrap();
    assert!(replayed.status.success(), "corvid replay {}: {}", trace.display(), said(&replayed));
}

#[test]
fn a_jobs_trace_names_its_program_and_replays_alike_on_both_tiers() {
    let (_interpreted_dir, interpreted) = worked_trace("", &[]);
    let staticlib = corvid_test_paths::linked_test_tools_staticlib();
    let (_native_dir, native) =
        worked_trace("[jobs]\nrun = \"native\"\n", &[("CORVID_RUNTIME_STATICLIB_OVERRIDE", staticlib.as_os_str())]);

    let way = "../../../src/main.cor";
    assert_eq!(named_source(&interpreted).as_deref(), Some(way), "the interpreter's job trace names its program");
    assert_eq!(named_source(&native).as_deref(), Some(way), "the compiled job runner's trace names its program");
    replays(&interpreted);
    replays(&native);
}
