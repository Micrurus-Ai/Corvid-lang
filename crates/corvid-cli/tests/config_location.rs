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

/// A program that calls the MCP server its project's `corvid.toml`
/// declares. Its answer shows whether the run read that file.
const CALLS_A_SERVER: &str = r#"import "std:mcp" use mcp_call

agent main() -> String:
    return match mcp_call("explainer", "explain", "{\"code\": \"E0208\"}"):
        Ok(text) -> text
        Err(why) -> "refused: " + why
"#;

/// `corvid run` reads the project's `corvid.toml` on either tier. A built
/// binary reads the file beside itself, and `corvid run` keeps the binary
/// in its build cache, so the native tier did not see the project's file:
/// here it answered "MCP server `explainer` is not configured" where the
/// interpreter called the server.
#[test]
fn corvid_run_reads_the_projects_file_on_both_tiers() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("app");
    std::fs::create_dir_all(&project).unwrap();
    let answered = dir.path().join("answered.cor");
    std::fs::write(&answered, PROGRAM).unwrap();
    std::fs::write(
        project.join("corvid.toml"),
        format!(
            "[mcp.servers.explainer]\ncommand = [{:?}, \"mcp\", \"serve\", {:?}]\ntrust = \"autonomous\"\n",
            env!("CARGO_BIN_EXE_corvid"),
            answered.display().to_string()
        ),
    )
    .unwrap();
    std::fs::write(project.join("main.cor"), CALLS_A_SERVER).unwrap();
    let staticlib = corvid_test_paths::linked_test_tools_staticlib();
    let on = |target: &str| {
        let out = Command::new(env!("CARGO_BIN_EXE_corvid"))
            .args(["run", "--target", target])
            .arg(project.join("main.cor"))
            .current_dir(dir.path())
            .env_remove("CORVID_CONFIG")
            .env("CORVID_RUNTIME_STATICLIB_OVERRIDE", &staticlib)
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap();
        assert!(out.status.success(), "--target {target}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).to_string()
    };
    let interpreted = on("interpreter");
    assert!(interpreted.contains("E0208") && !interpreted.contains("refused"), "{interpreted}");
    assert_eq!(on("native"), interpreted, "the built run reads the project's file as the interpreter does");
}
