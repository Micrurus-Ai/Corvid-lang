//! `corvid build` shows the warnings `corvid check` shows, in the same
//! words, whatever it builds for and whether it builds or stops. A warning
//! never stops a build. It showed none: a developer who only built never
//! learned of a parameter nobody reads or a call nobody can approve.

use std::path::Path;
use std::process::{Command, Output};

/// A program with one warning: `unused` is a parameter the body never reads.
const ONE_WARNING: &str = "agent echo(n: Int, unused: Int) -> Int:\n    return n\n\nagent main() -> Int:\n    return echo(1, 2)\n";

fn corvid(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .output()
        .expect("run corvid")
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// What `corvid check` prints for the program's warnings: its stderr up to
/// and including the count.
fn warnings_check_shows(dir: &Path, file: &str) -> String {
    let checked = stderr(&corvid(dir, &["check", file]));
    let end = [" warning.\n", " warnings.\n"].iter().find_map(|end| checked.find(end).map(|at| at + end.len()));
    let shown = checked[..end.unwrap_or_else(|| panic!("`corvid check` shows a warning: {checked}"))].to_string();
    assert!(shown.contains("unused"), "the warning names the parameter: {shown}");
    shown
}

fn project(source: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("main.cor"), source).expect("write");
    dir
}

#[test]
fn a_native_build_shows_the_warnings_and_still_builds() {
    let dir = project(ONE_WARNING);
    let expected = warnings_check_shows(dir.path(), "main.cor");
    let built = corvid(dir.path(), &["build", "main.cor"]);
    let said = stderr(&built);
    assert!(built.status.success(), "a warning does not stop the build: {said}");
    assert!(String::from_utf8_lossy(&built.stdout).starts_with("built: "), "stdout is unchanged: {said}");
    assert!(said.contains(&expected), "the build shows what check shows.\ncheck:\n{expected}\nbuild:\n{said}");
}

#[test]
fn a_wasm_build_shows_the_warnings_and_still_builds() {
    let dir = project(ONE_WARNING);
    let expected = warnings_check_shows(dir.path(), "main.cor");
    let built = corvid(dir.path(), &["build", "main.cor", "--target=wasm"]);
    let said = stderr(&built);
    assert!(built.status.success(), "a warning does not stop the build: {said}");
    assert!(said.contains(&expected), "the build shows what check shows.\ncheck:\n{expected}\nbuild:\n{said}");
}

/// A build that stops for an error shows the warnings beside it, as check
/// does.
#[test]
fn a_build_that_stops_shows_the_warnings_beside_its_errors() {
    let dir = project("agent echo(n: Int, unused: Int) -> Int:\n    return \"n\"\n\nagent main() -> Int:\n    return echo(1, 2)\n");
    let expected = warnings_check_shows(dir.path(), "main.cor");
    let built = corvid(dir.path(), &["build", "main.cor"]);
    let said = stderr(&built);
    assert!(!built.status.success(), "the error stops the build: {said}");
    assert!(said.contains(&expected), "the build shows what check shows.\ncheck:\n{expected}\nbuild:\n{said}");
    assert!(said.contains(" found."), "and its errors: {said}");
}
