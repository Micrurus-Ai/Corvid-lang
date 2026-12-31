//! A run whose trace cannot be written goes on, and says once that it is not
//! recorded, on the interpreter and in a built program. It said nothing: a
//! person who asked for a record, or a server on a read-only disk, found
//! out when the record was needed.

use std::path::Path;
use std::process::Command;

/// Reading the clock is a step both engines record.
const PROGRAM: &str = r#"import "std:time" use time_now

agent main() -> Int:
    started = time_now()
    if started > Instant.from_epoch_milliseconds(0):
        return 7
    return 0
"#;

/// What the run said on standard error, having answered 7.
fn said(dir: &Path, target: &str, trace: &Path) -> String {
    let ran = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .current_dir(dir)
        .args(["run", "--target", target, "main.cor"])
        .env("CORVID_TRACE_PATH", trace)
        .output()
        .unwrap();
    let (out, err) = (String::from_utf8_lossy(&ran.stdout), String::from_utf8_lossy(&ran.stderr).into_owned());
    assert!(ran.status.success() && out.trim() == "7", "on {target}: {out}\n{err}");
    err
}

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    dir
}

#[test]
fn a_trace_that_cannot_be_opened_is_said_once_and_the_run_goes_on() {
    let dir = project();
    // Under a file, and a folder: neither can be opened to write, by anyone.
    for nowhere in [dir.path().join("main.cor").join("run.jsonl"), dir.path().to_path_buf()] {
        for target in ["interp", "native"] {
            let err = said(dir.path(), target, &nowhere);
            assert_eq!(err.matches("corvid: warning: nothing is recorded: the trace").count(), 1, "on {target}: {err}");
            assert!(err.contains(&nowhere.display().to_string()), "on {target}, the file is named: {err}");
        }
    }
    let kept = dir.path().join("kept/run.jsonl");
    for target in ["interp", "native"] {
        let err = said(dir.path(), target, &kept);
        assert!(!err.contains("recorded"), "on {target}, a trace that is written says nothing: {err}");
    }
    assert!(kept.exists());
}

/// A disk with no room left, as Linux stands in for one.
#[cfg(target_os = "linux")]
#[test]
fn a_trace_that_stops_being_written_is_said_once() {
    let dir = project();
    for target in ["interp", "native"] {
        let err = said(dir.path(), target, Path::new("/dev/full"));
        assert_eq!(err.matches("corvid: warning: some of what ran is not recorded").count(), 1, "on {target}: {err}");
    }
}
