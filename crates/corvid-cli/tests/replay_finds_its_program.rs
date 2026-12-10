//! `corvid replay <trace>` finds the program the trace is a run of, and
//! says in plain words where a changed program left the recorded run
//! (market readiness, item 21). A trace made by `corvid run` did not
//! name its program, so every replay needed `--source`, and a divergence
//! printed the recorded event as a Rust debug struct.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn corvid(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_corvid")).current_dir(dir).args(args).env_remove("CORVID_MODEL").output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A new project, run once on the interpreter; the project and its trace.
fn a_recorded_run(tmp: &Path) -> (PathBuf, PathBuf) {
    a_recorded_run_with(tmp, &["run", "--target", "interp"])
}

fn a_recorded_run_with(tmp: &Path, run: &[&str]) -> (PathBuf, PathBuf) {
    let created = corvid(tmp, &["new", "notes"]);
    assert!(created.status.success(), "{created:?}");
    let project = tmp.join("notes");
    let ran = corvid(&project, run);
    assert!(ran.status.success(), "{}", text(&ran.stderr));
    let traces: Vec<PathBuf> = std::fs::read_dir(project.join("target/trace")).unwrap().map(|entry| entry.unwrap().path()).collect();
    assert_eq!(traces.len(), 1, "{traces:?}");
    (project, traces[0].clone())
}

#[test]
fn a_trace_made_by_run_replays_without_being_told_its_source() {
    let tmp = tempfile::tempdir().unwrap();
    let (project, trace) = a_recorded_run(tmp.path());

    // The header names the program by the way from the trace to it, so
    // the trace holds no path of this machine.
    let header: serde_json::Value = serde_json::from_str(std::fs::read_to_string(&trace).unwrap().lines().next().unwrap()).unwrap();
    assert_eq!(header["source_path"], "../../src/main.cor", "{header}");

    // From the project, and from somewhere else.
    for from in [project.as_path(), tmp.path()] {
        let replayed = corvid(from, &["replay", trace.to_str().unwrap()]);
        assert!(replayed.status.success(), "from {}: {}", from.display(), text(&replayed.stderr));
        assert!(text(&replayed.stdout).contains("replay completed"), "{}", text(&replayed.stdout));
    }

    // The project moved: its traces still replay.
    let moved = tmp.path().join("moved");
    std::fs::rename(&project, &moved).unwrap();
    let trace = moved.join("target/trace").join(trace.file_name().unwrap());
    let replayed = corvid(tmp.path(), &["replay", trace.to_str().unwrap()]);
    assert!(replayed.status.success(), "{}", text(&replayed.stderr));
}

/// `corvid run` as a newcomer types it, which runs native code.
#[test]
fn a_default_run_names_its_program_too() {
    let tmp = tempfile::tempdir().unwrap();
    let (_, trace) = a_recorded_run_with(tmp.path(), &["run"]);
    let header: serde_json::Value = serde_json::from_str(std::fs::read_to_string(&trace).unwrap().lines().next().unwrap()).unwrap();
    assert_eq!(header["source_path"], "../../src/main.cor", "{header}");
    let replayed = corvid(tmp.path(), &["replay", trace.to_str().unwrap()]);
    assert!(replayed.status.success(), "{}", text(&replayed.stderr));
}

#[test]
fn a_changed_program_is_told_where_it_left_the_recorded_run_in_plain_words() {
    let tmp = tempfile::tempdir().unwrap();
    let (project, trace) = a_recorded_run(tmp.path());

    // The program now asks its prompt something else.
    let main = project.join("src/main.cor");
    let source = std::fs::read_to_string(&main).unwrap();
    assert!(source.contains("Buy milk"), "the starter's notes: {source}");
    std::fs::write(&main, source.replace("Buy milk", "Buy bread")).unwrap();

    let replayed = corvid(&project, &["replay", trace.to_str().unwrap()]);
    assert!(!replayed.status.success(), "a changed question is not the recorded run");
    let said = text(&replayed.stderr);
    assert!(said.contains("replay divergence at step") && said.contains("of the trace): the trace recorded `"), "{said}");
    assert!(said.contains("recorded: {\""), "the recorded event as the trace writes it: {said}");
    for debug in ["LlmCall {", "ToolCall {", "Some(", "ts_ms"] {
        assert!(!said.contains(debug), "`{debug}` is Rust's debug form or noise: {said}");
    }
}

#[test]
fn a_trace_that_names_no_program_says_what_to_pass() {
    let tmp = tempfile::tempdir().unwrap();
    let (project, trace) = a_recorded_run(tmp.path());
    // A trace as an older Corvid wrote it: no `source_path` in the header.
    let old: String = std::fs::read_to_string(&trace)
        .unwrap()
        .lines()
        .enumerate()
        .map(|(index, line)| {
            let mut event: serde_json::Value = serde_json::from_str(line).unwrap();
            if index == 0 {
                event.as_object_mut().unwrap().remove("source_path");
            }
            format!("{event}\n")
        })
        .collect();
    std::fs::write(&trace, old).unwrap();

    let refused = corvid(&project, &["replay", trace.to_str().unwrap()]);
    assert!(!refused.status.success());
    let said = text(&refused.stderr);
    assert!(said.contains("does not name the program") && said.contains("--source <FILE>"), "{said}");
    assert!(!said.contains("SchemaHeader"), "no internal names: {said}");

    let told = corvid(&project, &["replay", trace.to_str().unwrap(), "--source", "src/main.cor"]);
    assert!(told.status.success(), "{}", text(&told.stderr));
}
