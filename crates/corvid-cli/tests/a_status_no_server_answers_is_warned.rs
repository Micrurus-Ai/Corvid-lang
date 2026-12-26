//! An error variant's `@status(code)` is answered by no server yet: both
//! answer a returned error `422`, with the error in the body. `corvid check`
//! and `corvid build` say so at the attribute (W0703), and the program still
//! builds; a program without `@status` is not warned.

use std::path::Path;
use std::process::{Command, Output};

const WITH_STATUS: &str = r#"traces: none

public type LookupError:
    @status(404)
    | NotFound
    | Hidden(reason: String)

server catalog:
    route GET "/books/{id: Int}" -> json Result<String, LookupError>:
        if path.id == 1:
            return Ok("Dune")
        return Err(NotFound)
"#;

fn corvid(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE")
        .output()
        .expect("run corvid")
}

fn project(source: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("main.cor"), source).expect("write");
    dir
}

const SAID: &str = "no server answers with `@status(404)` yet: a route or action that returns `LookupError.NotFound` as its error is answered 422, not 404";

#[test]
fn check_and_build_warn_at_the_status_and_the_server_still_builds() {
    let dir = project(WITH_STATUS);
    let checked = corvid(dir.path(), &["check", "main.cor"]);
    let said = String::from_utf8_lossy(&checked.stderr).into_owned();
    assert!(checked.status.success(), "a warning does not stop the program: {said}");
    assert_eq!(said.matches("W0703").count(), 1, "{said}");
    assert!(said.contains(SAID), "{said}");
    assert!(said.contains("@status(404)"), "the warning shows the attribute: {said}");

    let built = corvid(dir.path(), &["build", "main.cor", "--target=server"]);
    let said = String::from_utf8_lossy(&built.stderr).into_owned();
    assert!(built.status.success(), "a warning does not stop the build: {said}{}", String::from_utf8_lossy(&built.stdout));
    assert_eq!(said.matches("W0703").count(), 1, "{said}");
    assert!(said.contains(SAID), "{said}");
}

#[test]
fn a_program_without_a_status_is_not_warned() {
    let dir = project(&WITH_STATUS.replace("    @status(404)\n", ""));
    let checked = corvid(dir.path(), &["check", "main.cor"]);
    let said = String::from_utf8_lossy(&checked.stderr).into_owned();
    assert!(checked.status.success(), "{said}");
    assert!(!said.contains("W0703"), "{said}");
}
