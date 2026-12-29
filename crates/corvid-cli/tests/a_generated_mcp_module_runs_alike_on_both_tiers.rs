//! The module `corvid add mcp` writes runs on the interpreter and in native
//! code alike. Each wrapper puts its arguments in a record and writes them
//! with `to_json()`, which both tiers compile, where it once built them with
//! the JSON builder, which native code refuses: a program that imported a
//! server's typed module could not be built.
//!
//! The outside server is a real local stdio MCP server, `corvid mcp serve`,
//! whose `explain` tool answers what a diagnostic code means.

use std::path::Path;
use std::process::{Command, Output, Stdio};

const PROGRAM: &str = r#"import "./mcp/explainer" as explainer

agent main() -> String:
    return match explainer.explain("E0208"):
        Ok(text) -> text
        Err(why) -> "refused: " + why
"#;

/// The program the outside MCP server answers about; `explain` does not
/// read it, but `corvid mcp serve` needs a project.
const ANSWERED: &str = "agent main() -> Int:\n    return 1\n";

fn corvid(project: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.current_dir(project).stdin(Stdio::null()).env_remove("CORVID_CONFIG");
    command
}

fn said(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

#[test]
fn a_generated_mcp_module_answers_alike_on_the_interpreter_and_built() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("app");
    std::fs::create_dir_all(project.join("src")).unwrap();
    std::fs::write(project.join("corvid.toml"), "").unwrap();
    let answered = dir.path().join("answered.cor");
    std::fs::write(&answered, ANSWERED).unwrap();

    let mut add = corvid(&project);
    add.args(["add", "mcp", "explainer", "--trusted"]);
    for part in [env!("CARGO_BIN_EXE_corvid"), "mcp", "serve", &answered.display().to_string()] {
        add.arg("--cmd").arg(part);
    }
    let added = add.output().unwrap();
    assert!(added.status.success(), "corvid add mcp: {}", said(&added));
    let module = std::fs::read_to_string(project.join("src").join("mcp").join("explainer.cor")).unwrap();
    assert!(!module.contains("json_object"), "the module needs no JSON builder:\n{module}");
    std::fs::write(project.join("src").join("main.cor"), PROGRAM).unwrap();

    let ran = corvid(&project).args(["run", "--target", "interpreter", "src/main.cor"]).output().unwrap();
    assert!(ran.status.success(), "corvid run: {}", said(&ran));
    let answer = String::from_utf8_lossy(&ran.stdout).to_string();
    assert!(answer.contains("E0208") && !answer.starts_with("refused"), "{answer}");

    let built = corvid(&project).args(["build", "src/main.cor"]).output().unwrap();
    assert!(built.status.success(), "corvid build: {}", said(&built));
    let binary = project.join("target").join("bin").join(if cfg!(windows) { "main.exe" } else { "main" });
    let native = Command::new(&binary)
        .current_dir(&project)
        .stdin(Stdio::null())
        .env("CORVID_CONFIG", project.join("corvid.toml"))
        .output()
        .unwrap();
    assert!(native.status.success(), "the built program: {}", said(&native));
    assert_eq!(String::from_utf8_lossy(&native.stdout), answer, "{}", said(&native));
}

/// A module an earlier `corvid add mcp` wrote, with the JSON builder.
const EARLIER_MODULE: &str = r#"import "std:mcp" use mcp_call
import "std:json" use json_object_new, json_object_set_string, json_object_finish

public agent explain(code: String) -> Result<String, String>:
    args = json_object_new()
    args = json_object_set_string(args, "code", code)
    return mcp_call("explainer", "explain", json_object_finish(args))
"#;

/// A module an earlier `corvid add mcp` wrote, which builds its arguments
/// with std:json's builder, runs alike on both engines: `corvid build`
/// used to refuse it and ask for it to be regenerated.
#[test]
fn a_module_an_earlier_corvid_add_mcp_wrote_runs_alike_on_both_engines() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("app");
    std::fs::create_dir_all(project.join("src").join("mcp")).unwrap();
    let answered = dir.path().join("answered.cor");
    std::fs::write(&answered, ANSWERED).unwrap();
    let command = format!("{:?}", [env!("CARGO_BIN_EXE_corvid").to_string(), "mcp".into(), "serve".into(), answered.display().to_string()]);
    std::fs::write(
        project.join("corvid.toml"),
        format!("[mcp.servers.explainer]\ncommand = {command}\ntrust = \"autonomous\"\n"),
    )
    .unwrap();
    std::fs::write(project.join("src").join("mcp").join("explainer.cor"), EARLIER_MODULE).unwrap();
    std::fs::write(project.join("src").join("main.cor"), PROGRAM).unwrap();

    let ran = corvid(&project).args(["run", "--target", "interpreter", "src/main.cor"]).output().unwrap();
    assert!(ran.status.success(), "corvid run: {}", said(&ran));
    let answer = String::from_utf8_lossy(&ran.stdout).to_string();
    assert!(answer.contains("E0208") && !answer.starts_with("refused"), "{answer}");

    let built = corvid(&project).args(["build", "src/main.cor"]).output().unwrap();
    assert!(built.status.success(), "corvid build: {}", said(&built));
    let binary = project.join("target").join("bin").join(if cfg!(windows) { "main.exe" } else { "main" });
    let native = Command::new(&binary)
        .current_dir(&project)
        .stdin(Stdio::null())
        .env("CORVID_CONFIG", project.join("corvid.toml"))
        .output()
        .unwrap();
    assert!(native.status.success(), "the built program: {}", said(&native));
    assert_eq!(String::from_utf8_lossy(&native.stdout), answer, "{}", said(&native));
}
