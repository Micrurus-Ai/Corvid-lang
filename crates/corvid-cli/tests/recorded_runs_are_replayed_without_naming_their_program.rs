//! `corvid test --from-traces DIR` replays each recorded run against the
//! program its trace names, as `corvid replay` does. It asked for
//! `--from-traces-source` every time, which its own message said would one
//! day not be needed, long after traces named their program. Runs of two
//! programs could not be one suite, since the flag names one.

use std::path::Path;
use std::process::Command;

fn corvid(dir: &Path, args: &[&str]) -> (Option<i32>, String) {
    let ran = Command::new(env!("CARGO_BIN_EXE_corvid")).current_dir(dir).args(args).env_remove("CORVID_TRACE_PATH").env_remove("CORVID_TRACE_DISABLE").output().unwrap();
    (ran.status.code(), format!("{}{}", String::from_utf8_lossy(&ran.stdout), String::from_utf8_lossy(&ran.stderr)))
}

/// A program that reads the clock, which a trace records, and answers `answer`.
fn program(answer: &str) -> String {
    format!("import \"std:time\" use time_now\n\nagent main() -> String:\n    started = time_now()\n    return \"{answer}\"\n")
}

#[test]
fn recorded_runs_of_two_programs_are_one_suite() {
    let dir = tempfile::tempdir().unwrap();
    for (file, answer) in [("first.cor", "one"), ("second.cor", "two")] {
        std::fs::write(dir.path().join(file), program(answer)).unwrap();
        let (status, said) = corvid(dir.path(), &["run", "--target", "interp", file]);
        assert_eq!(status, Some(0), "{said}");
    }
    let suite = ["test", "--from-traces", "target/trace"];
    let (status, said) = corvid(dir.path(), &suite);
    assert_eq!(status, Some(0), "{said}");
    assert!(said.contains("2 trace(s) selected"), "{said}");

    // One program answers otherwise now: its run is the one reported.
    std::fs::write(dir.path().join("second.cor"), program("three")).unwrap();
    let (status, said) = corvid(dir.path(), &suite);
    assert_ne!(status, Some(0), "{said}");
    assert!(said.contains("1") && said.to_lowercase().contains("diverged"), "{said}");

    // The flag still names one program for every trace.
    std::fs::write(dir.path().join("second.cor"), program("two")).unwrap();
    let (status, said) = corvid(dir.path(), &["test", "--from-traces", "target/trace", "--from-traces-source", "first.cor"]);
    assert_ne!(status, Some(0), "the second program's run is not the first's: {said}");
}
