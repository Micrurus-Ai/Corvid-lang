//! A program that groups a stream and merges streams (`split_by`, `merge`,
//! `ordered_by`) builds with `corvid build`, and the built program prints
//! what `corvid run` prints.
//!
//! Native code ran the three operations from #1402, and the parity tests
//! held them by compiling straight to a binary. `corvid build` still
//! refused each one ("the stream operators run on the interpreter for
//! now"), because the driver's check of what native code runs was not
//! changed with them. This test goes through the commands a developer uses.

use std::path::Path;
use std::process::{Command, Output};

const PROGRAM: &str = "\
type Event:
    kind: String
    n: Int

agent events() -> Stream<Event>:
    yield Event(\"bug\", 1)
    yield Event(\"feature\", 2)
    yield Event(\"bug\", 3)
    yield Event(\"chore\", 4)

agent main() -> String:
    written = \"\"
    for group in events().split_by(\"kind\"):
        for event in group:
            written = written + event.n.to_string()
        written = written + \" \"
    for event in merge(events().split_by(\"kind\")).ordered_by(\"fair_round_robin\"):
        written = written + event.n.to_string()
    return written
";

fn corvid(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_corvid")).args(args).current_dir(dir).output().unwrap()
}

fn text(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

#[test]
fn a_program_that_fans_a_stream_out_builds_and_answers_as_it_runs() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("events.cor"), PROGRAM).unwrap();

    let interpreted = corvid(dir.path(), &["run", "--target", "interp", "events.cor"]);
    assert!(interpreted.status.success(), "{}", text(&interpreted));
    assert!(String::from_utf8_lossy(&interpreted.stdout).contains("13 2 4 1243"), "{}", text(&interpreted));

    let build = corvid(dir.path(), &["build", "events.cor"]);
    assert!(build.status.success(), "the program builds: {}", text(&build));
    let binary = dir.path().join("target/bin").join(if cfg!(windows) { "events.exe" } else { "events" });
    let built = Command::new(&binary).current_dir(dir.path()).output().unwrap();
    assert!(built.status.success(), "{}", text(&built));
    assert_eq!(String::from_utf8_lossy(&built.stdout), String::from_utf8_lossy(&interpreted.stdout));

    // `corvid run --target native` takes it too.
    let native = corvid(dir.path(), &["run", "--target", "native", "events.cor"]);
    assert!(native.status.success(), "{}", text(&native));
    assert!(String::from_utf8_lossy(&native.stdout).contains("13 2 4 1243"), "{}", text(&native));
}
