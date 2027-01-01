//! `corvid build --target=server` writes a Rust program and compiles it,
//! and whatever that compile warns is shown to the person building. A
//! warning there is about code Corvid wrote, which they cannot change, so
//! a built server compiles without one. The project board is built here
//! because it holds most of what a server can be: tables, sign-in,
//! actions, pages, routes and approvals.

use std::path::Path;
use std::process::Command;

#[test]
fn the_project_board_builds_as_a_server_without_a_warning() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/project_board");
    let dir = tempfile::tempdir().unwrap();
    std::fs::copy(root.join("src/main.cor"), dir.path().join("main.cor")).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(["build", "main.cor", "--target=server"])
        .current_dir(dir.path())
        .env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE")
        // CI asks Cargo for colour, and a coloured line does not begin with
        // `warning`: this test saw none of them there.
        .env("CARGO_TERM_COLOR", "never")
        .output()
        .expect("run corvid build");
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success(), "build: {said}");
    let warnings: Vec<&str> = said.lines().filter(|line| line.trim_start().starts_with("warning")).collect();
    assert!(warnings.is_empty(), "the generated server warned:\n{said}");
}
