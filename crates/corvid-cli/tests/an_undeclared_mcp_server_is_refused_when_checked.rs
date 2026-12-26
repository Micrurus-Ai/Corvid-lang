//! A call to an MCP server the project's `corvid.toml` does not declare is
//! refused by `corvid check` (`E0290`), in the module where the call is
//! written, naming the server and the lines to add. Before, it checked
//! clean and the call answered "not configured" each time it ran.

use std::process::Command;

/// A module like the one `corvid add mcp` writes, with the server's name
/// mistyped: the project declares `notes`.
const WRAPPER: &str = r#"import "std:mcp" use mcp_call

public agent list_notes() -> Result<String, String>:
    return mcp_call("noets", "list", "{}")
"#;

const MAIN: &str = r#"import "./mcp/notes" as notes

agent main() -> String:
    return match notes.list_notes():
        Ok(text) -> text
        Err(why) -> "refused: " + why
"#;

fn project(config: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("src/mcp")).unwrap();
    std::fs::write(dir.path().join("corvid.toml"), config).unwrap();
    std::fs::write(dir.path().join("src/mcp/notes.cor"), WRAPPER).unwrap();
    std::fs::write(dir.path().join("src/main.cor"), MAIN).unwrap();
    dir
}

fn check(dir: &tempfile::TempDir) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(["check", "src/main.cor"])
        .current_dir(dir.path())
        .env_remove("CORVID_CONFIG")
        .output()
        .unwrap();
    (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

#[test]
fn corvid_check_refuses_a_call_to_a_server_the_project_does_not_declare() {
    let dir = project("[mcp.servers.notes]\nurl = \"http://127.0.0.1:9/notes\"\n");
    let (passed, said) = check(&dir);
    assert!(!passed, "an undeclared server checked clean:\n{said}");
    assert!(said.contains("E0290"), "{said}");
    assert!(said.contains("MCP server `noets`") && said.contains("it declares `notes`"), "{said}");
    assert!(said.contains("notes.cor"), "the refusal names the module the call is in:\n{said}");
    assert!(said.contains("if you meant `notes`") && said.contains("corvid add mcp noets") && said.contains("[mcp.servers.noets]"), "{said}");
}

#[test]
fn corvid_check_passes_once_the_server_is_declared() {
    let dir = project("[mcp.servers.noets]\nurl = \"http://127.0.0.1:9/notes\"\ntrust = \"autonomous\"\n");
    let (passed, said) = check(&dir);
    assert!(passed, "{said}");
    assert!(!said.contains("E0290"), "{said}");
}
