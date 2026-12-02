//! Config location CL-1 (`docs/proposals/config-location.md`): a running
//! program reads the configuration its runner names, never one near the
//! directory it was started in, and a named file that is missing or broken
//! stops the program at start.

use std::process::Command;

fn run(dir: &std::path::Path, cwd: &std::path::Path, config: Option<&std::path::Path>) -> std::process::Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.args(["run", "--target", "interpreter"]).arg(dir.join("main.cor")).current_dir(cwd).env_remove("CORVID_CONFIG");
    if let Some(config) = config {
        command.env("CORVID_CONFIG", config);
    }
    command.output().unwrap()
}

const PROGRAM: &str = "agent main() -> Int:\n    return 42\n";

#[test]
fn a_missing_configured_file_stops_the_run_naming_it() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    let missing = dir.path().join("deploy").join("corvid.toml");
    let out = run(dir.path(), dir.path(), Some(&missing));
    assert!(!out.status.success(), "a configuration that is named must exist");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("CORVID_CONFIG") && stderr.contains("corvid.toml"), "{stderr}");
}

#[test]
fn a_broken_project_file_stops_the_run_instead_of_being_ignored() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    std::fs::write(dir.path().join("corvid.toml"), "[llm.models.haiku\n").unwrap();
    let out = run(dir.path(), dir.path(), None);
    assert!(!out.status.success(), "a broken corvid.toml is never read as absent");
}

/// A `corvid.toml` in a parent of the working directory belongs to no
/// program the run names, so it is not read: here a broken one would stop
/// the run if it were.
#[test]
fn a_stray_file_near_the_working_directory_is_not_read() {
    let outer = tempfile::tempdir().unwrap();
    std::fs::write(outer.path().join("corvid.toml"), "[llm.models.haiku\n").unwrap();
    let cwd = outer.path().join("somewhere");
    std::fs::create_dir(&cwd).unwrap();
    let program = tempfile::tempdir().unwrap();
    std::fs::write(program.path().join("main.cor"), PROGRAM).unwrap();
    let out = run(program.path(), &cwd, None);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(String::from_utf8_lossy(&out.stdout).contains("42"));
}
