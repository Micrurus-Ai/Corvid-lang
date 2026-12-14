//! `corvid test` writes its trace where `corvid run` does: `target/trace`
//! at the project's root.
//!
//! It used to write `src/target/trace`, beside the source file, by a
//! second copy of the rule. A new project's `.gitignore` covers `/target`
//! and not `src/target`, so the files showed up as changes to commit, and
//! `corvid trace list` did not list them (market readiness item 128, from
//! the second AI tester). Both commands now use
//! `corvid_driver::trace_dir_for`.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const PROVIDER_KEYS: &[&str] = &["ANTHROPIC_API_KEY", "OPENAI_API_KEY", "OPENAI_COMPAT_API_KEY", "GEMINI_API_KEY"];

fn corvid(dir: &Path, args: &[&str]) -> Output {
    let mut cmd = Command::new(PathBuf::from(env!("CARGO_BIN_EXE_corvid")));
    cmd.args(args).current_dir(dir);
    for key in PROVIDER_KEYS.iter().chain(["CORVID_ANSWERS", "CORVID_TEST_MOCK_LLM", "CORVID_MODEL"].iter()) {
        cmd.env_remove(key);
    }
    cmd.output().expect("run corvid")
}

fn text(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

fn traces_in(dir: &Path) -> usize {
    std::fs::read_dir(dir).map_or(0, |entries| entries.flatten().filter(|entry| entry.path().extension().is_some_and(|ext| ext == "jsonl")).count())
}

#[test]
fn a_new_projects_test_run_leaves_its_trace_under_the_projects_target() {
    let home = tempfile::tempdir().unwrap();
    let created = corvid(home.path(), &["new", "hello"]);
    assert!(created.status.success(), "{}", text(&created));
    let project = home.path().join("hello");

    // Both ways a person runs it: the whole project, and one file by path.
    for args in [&["test"][..], &["test", "src/main.cor"][..]] {
        let run = corvid(&project, args);
        assert!(run.status.success(), "{args:?}: {}", text(&run));
    }

    assert!(!project.join("src").join("target").exists(), "nothing is written beside the source");
    assert_eq!(traces_in(&project.join("target").join("trace")), 2, "one trace per test run, where `corvid run` writes its own");

    // The project's own `.gitignore` covers what the run wrote.
    let ignored = std::fs::read_to_string(project.join(".gitignore")).unwrap();
    assert!(ignored.lines().any(|line| line == "/target"), "{ignored}");
}
