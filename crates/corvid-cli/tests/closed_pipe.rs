//! A command whose reader has gone ends quietly. `corvid migrate status |
//! head -1` used to end with "failed printing to stdout: Broken pipe" and
//! "worker thread panicked", because a print that cannot print panics.

use std::process::{Command, Stdio};

/// Run `corvid` with `args` and nobody reading its output: the reading
/// end of its stdout is closed before it prints. Its exit code and what
/// it wrote to stderr.
fn with_no_reader(dir: &std::path::Path, args: &[&str]) -> (Option<i32>, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(args)
        .current_dir(dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    let out = child.wait_with_output().unwrap();
    (out.status.code(), String::from_utf8_lossy(&out.stderr).into_owned())
}

#[test]
fn a_command_whose_reader_left_ends_without_a_panic() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("migrations")).unwrap();
    std::fs::write(dir.path().join("migrations/001_create.sql"), "CREATE TABLE t (id TEXT);
").unwrap();
    // Several commands that print more than one line.
    for args in [&["--help"][..], &["migrate", "status", "--dir", "migrations", "--database", "app.sqlite"][..], &["tour", "--list"][..]] {
        let (code, said) = with_no_reader(dir.path(), args);
        assert!(!said.contains("panicked") && !said.contains("failed printing"), "corvid {args:?}: {said}");
        assert_ne!(code, Some(101), "corvid {args:?} must not end as a panic: {said}");
    }
}

/// It stops at the print, after what the command was asked to do: a
/// migration is applied even when nobody reads the report.
#[test]
fn a_migration_is_applied_though_nobody_reads_the_report() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("migrations")).unwrap();
    std::fs::write(dir.path().join("migrations/001_create.sql"), "CREATE TABLE t (id TEXT);
").unwrap();
    let (code, said) = with_no_reader(dir.path(), &["migrate", "up", "--dir", "migrations", "--database", "app.sqlite", "--state", "state.json"]);
    assert!(!said.contains("panicked"), "{said}");
    assert_ne!(code, Some(101), "{said}");

    let status = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(["migrate", "status", "--dir", "migrations", "--database", "app.sqlite", "--state", "state.json"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    let report = String::from_utf8_lossy(&status.stdout);
    assert!(report.starts_with("app.sqlite is up to date: 1 migration applied, none pending"), "{report}");
}
