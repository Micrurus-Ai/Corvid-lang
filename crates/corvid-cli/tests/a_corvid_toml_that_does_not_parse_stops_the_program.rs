//! A project's `corvid.toml` that does not parse stops every command that
//! would act on it, naming the file, the line and the column, and never
//! reads as no file: `[http] allow`, `[io] root`, MCP servers and every
//! other setting in it would otherwise fall back to their unset behaviour
//! without a word. No `corvid.toml` at all still runs as before.

use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

const PROGRAM: &str = "agent main() -> Int:\n    return 1\n";

/// A doubled `=` at line 2.
const UNPARSEABLE: &str = "[http]\nallow == [\"api.example.com\"]\n\n[io]\nroot = \"data\"\n";

fn corvid(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env_remove("CORVID_CONFIG")
        .env_remove("CORVID_HTTP_ALLOW")
        .env_remove("CORVID_IO_ROOT")
        .stdin(Stdio::null())
        .output()
        .expect("run corvid")
}

/// `corvid serve`, stopped after a minute if it starts serving, which a
/// server with a broken `corvid.toml` must never do.
fn serve(dir: &Path, file: &str) -> (Option<i32>, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(["serve", file, "--port", "0"])
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env_remove("CORVID_CONFIG")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start corvid serve");
    let started = Instant::now();
    while child.try_wait().expect("poll corvid serve").is_none() {
        if started.elapsed() > Duration::from_secs(60) {
            child.kill().ok();
            let output = child.wait_with_output().expect("collect corvid serve");
            panic!("`corvid serve` started with a corvid.toml that does not parse: {}", String::from_utf8_lossy(&output.stderr));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let output = child.wait_with_output().expect("collect corvid serve");
    (output.status.code(), String::from_utf8_lossy(&output.stderr).into_owned())
}

fn project(config: Option<&str>) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src").join("main.cor"), PROGRAM).unwrap();
    if let Some(config) = config {
        std::fs::write(dir.path().join("corvid.toml"), config).unwrap();
    }
    dir
}

/// The refusal names the file, where TOML stopped, and says to fix it.
fn assert_names_the_file_and_line(command: &str, code: Option<i32>, said: &str) {
    assert_ne!(code, Some(0), "`corvid {command}` ran with a corvid.toml that does not parse: {said}");
    assert!(said.contains("corvid.toml`"), "`corvid {command}` names the file: {said}");
    assert!(said.contains("line 2, column "), "`corvid {command}` names the line and column: {said}");
}

#[test]
fn check_run_build_and_serve_refuse_a_corvid_toml_that_does_not_parse() {
    let dir = project(Some(UNPARSEABLE));
    for args in [["check", "src/main.cor"], ["run", "src/main.cor"], ["build", "src/main.cor"], ["test", "src/main.cor"]] {
        let output = corvid(dir.path(), &args);
        assert_names_the_file_and_line(args[0], output.status.code(), &String::from_utf8_lossy(&output.stderr));
    }
    let (code, said) = serve(dir.path(), "src/main.cor");
    assert_names_the_file_and_line("serve", code, &said);
}

/// `corvid test dimensions` reads the `corvid.toml` of the folder it runs
/// in without compiling anything. It said "no corvid.toml found" and
/// checked the built-in dimensions only, passing.
#[test]
fn test_dimensions_refuses_a_corvid_toml_that_does_not_parse() {
    let dir = project(Some(UNPARSEABLE));
    let output = corvid(dir.path(), &["test", "dimensions"]);
    let said = format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    assert!(!said.contains("no corvid.toml found"), "a file that does not parse is not no file: {said}");
    assert_names_the_file_and_line("test dimensions", output.status.code(), &said);
}

#[test]
fn no_corvid_toml_still_runs() {
    let dir = project(None);
    // The interpreter, so the test does not build the native runtime.
    for args in [&["check", "src/main.cor"][..], &["run", "src/main.cor", "--target=interpreter"][..]] {
        let output = corvid(dir.path(), args);
        assert!(output.status.success(), "`corvid {}` without a corvid.toml: {}", args[0], String::from_utf8_lossy(&output.stderr));
    }
}
