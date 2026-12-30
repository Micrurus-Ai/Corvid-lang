//! A case's `@status(code)` is checked where it is written. A status a
//! returned error can have builds with nothing said, as both servers answer
//! with it. Any other stops `corvid check` and `corvid build` at the
//! attribute (E0749). W0703, which said no server answered with it, is
//! retired.

use std::path::Path;
use std::process::{Command, Output};

const WITH_STATUS: &str = r#"traces: none

public type LookupError:
    @status(404)
    | NotFound
    | Hidden(reason: String)

server catalog:
    timeout: 30s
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

#[test]
fn a_status_a_returned_error_can_have_builds_without_a_warning() {
    let dir = project(WITH_STATUS);
    let checked = corvid(dir.path(), &["check", "main.cor"]);
    let said = String::from_utf8_lossy(&checked.stderr).into_owned();
    assert!(checked.status.success(), "{said}");
    assert!(!said.contains("W0703") && !said.contains("warning"), "{said}");

    let built = corvid(dir.path(), &["build", "main.cor", "--target=server"]);
    let said = String::from_utf8_lossy(&built.stderr).into_owned();
    assert!(built.status.success(), "{said}{}", String::from_utf8_lossy(&built.stdout));
    assert!(!said.contains("W0703"), "{said}");
}

#[test]
fn a_status_no_returned_error_can_have_stops_check_and_build_at_the_attribute() {
    let dir = project(&WITH_STATUS.replace("@status(404)", "@status(302)"));
    for args in [&["check", "main.cor"][..], &["build", "main.cor", "--target=server"][..]] {
        let ran = corvid(dir.path(), args);
        let said = String::from_utf8_lossy(&ran.stderr).into_owned() + &String::from_utf8_lossy(&ran.stdout);
        assert!(!ran.status.success(), "{args:?}: {said}");
        assert_eq!(said.matches("E0749").count(), 1, "{args:?}: {said}");
        assert!(said.contains("`LookupError.NotFound` is answered with `302`"), "{args:?}: {said}");
        assert!(said.contains("@status(302)"), "the error shows the attribute: {said}");
    }
}
