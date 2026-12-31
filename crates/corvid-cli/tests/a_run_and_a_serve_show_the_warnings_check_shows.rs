//! `corvid run` and `corvid serve` show the warnings `corvid check` shows,
//! in the same words, once, on stderr, before the program runs or the
//! server listens. A warning never stops either. They showed none: a
//! developer who only ran or served a program never learned of a parameter
//! nobody reads.
//!
//! A run prints the program's own output on stdout, and people and scripts
//! read it, so the warnings go to stderr only.

mod serve_support;

use std::io::Read;
use std::path::Path;
use std::process::{Command, Output, Stdio};

/// A program with one warning: `unused` is a parameter the body never reads.
const ONE_WARNING: &str = "agent echo(n: Int, unused: Int) -> Int:\n    return n\n\nagent main() -> Int:\n    return echo(1, 2)\n";

/// A server whose route calls an agent with the same unread parameter.
const SERVER_WITH_A_WARNING: &str = r#"agent echo(n: Int, unused: Int) -> Int:
    return n

server shop:
    route GET "/count" -> json Int:
        return echo(1, 2)

traces: none
"#;

fn corvid(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .output()
        .expect("run corvid")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// What `corvid check` prints for the program's warnings: its stderr up to
/// and including the count.
fn warnings_check_shows(dir: &Path) -> String {
    let checked = text(&corvid(dir, &["check", "main.cor"]).stderr);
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

fn assert_run_shows_the_warnings(target: &str) {
    let dir = project(ONE_WARNING);
    let expected = warnings_check_shows(dir.path());
    let ran = corvid(dir.path(), &["run", "main.cor", target]);
    let said = text(&ran.stderr);
    assert!(ran.status.success(), "a warning does not stop the run: {said}");
    assert_eq!(text(&ran.stdout).trim_end(), "1", "stdout is the program's output only: {said}");
    assert!(said.contains(&expected), "the run shows what check shows.\ncheck:\n{expected}\nrun:\n{said}");
    assert_eq!(said.lines().filter(|line| line.ends_with(" warning.") || line.ends_with(" warnings.")).count(), 1, "the warnings are shown once: {said}");
}

#[test]
fn a_run_on_the_interpreter_shows_the_warnings_on_stderr_only() {
    assert_run_shows_the_warnings("--target=interpreter");
}

#[test]
fn a_native_run_shows_the_warnings_on_stderr_only() {
    assert_run_shows_the_warnings("--target=native");
}

/// A run that stops for an error shows the warnings beside it, as check
/// does.
#[test]
fn a_run_that_stops_shows_the_warnings_beside_its_errors() {
    let dir = project("agent echo(n: Int, unused: Int) -> Int:\n    return \"n\"\n\nagent main() -> Int:\n    return echo(1, 2)\n");
    let expected = warnings_check_shows(dir.path());
    let ran = corvid(dir.path(), &["run", "main.cor"]);
    let said = text(&ran.stderr);
    assert!(!ran.status.success(), "the error stops the run: {said}");
    assert!(text(&ran.stdout).is_empty(), "nothing on stdout: {said}");
    assert!(said.contains(&expected), "the run shows what check shows.\ncheck:\n{expected}\nrun:\n{said}");
    assert!(said.contains(" found."), "and its errors: {said}");
}

#[test]
fn a_serve_shows_the_warnings_once_and_still_listens() {
    let dir = project(SERVER_WITH_A_WARNING);
    let expected = warnings_check_shows(dir.path());
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command
        .args(["serve", "main.cor", "--listen", "127.0.0.1:0"])
        .current_dir(dir.path())
        .env("NO_COLOR", "1")
        .stderr(Stdio::piped());
    // The server listens: a warning does not stop it.
    let (mut child, port) = serve_support::serve_on_its_own_port(&mut command);
    let answer = serve_support::request(port, "GET", "/count", "", &[]);
    let _ = child.kill();
    let _ = child.wait();
    let mut said = String::new();
    child.stderr.take().expect("serve's stderr").read_to_string(&mut said).expect("read stderr");
    assert_eq!(answer.map(|(status, _, _)| status), Some(200), "the route answers: {said}");
    assert!(said.contains(&expected), "serve shows what check shows.\ncheck:\n{expected}\nserve:\n{said}");
    assert_eq!(said.lines().filter(|line| line.ends_with(" warning.") || line.ends_with(" warnings.")).count(), 1, "the warnings are shown once: {said}");
}
