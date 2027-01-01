//! A build removes the program built before only when it is about to write
//! another: one that cannot link, here for want of the runtime archive,
//! leaves the last program as it was, and it still runs.

use std::process::Command;

#[test]
fn a_build_that_cannot_link_leaves_the_program_built_before() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("main.cor");
    let build = |answer: i64| {
        std::fs::write(&source, format!("agent main() -> Int:\n    return {answer}\n")).unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
        command.args(["build", "main.cor"]).current_dir(dir.path());
        command
    };
    let program = dir.path().join("target/bin").join(format!("main{}", std::env::consts::EXE_SUFFIX));
    let answers = || String::from_utf8_lossy(&Command::new(&program).current_dir(dir.path()).output().unwrap().stdout).trim().to_string();

    let first = build(1).output().unwrap();
    assert!(first.status.success(), "{}", String::from_utf8_lossy(&first.stderr));
    assert_eq!(answers(), "1");

    let refused = build(2).env("CORVID_RUNTIME_STATICLIB_OVERRIDE", dir.path().join("no-such-archive")).output().unwrap();
    assert!(!refused.status.success() && String::from_utf8_lossy(&refused.stderr).contains("no-such-archive"), "{refused:?}");
    assert_eq!(answers(), "1", "the program built before still runs");

    assert!(build(3).output().unwrap().status.success());
    assert_eq!(answers(), "3");
}
