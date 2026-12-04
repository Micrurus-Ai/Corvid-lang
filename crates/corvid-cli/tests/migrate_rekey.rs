//! `corvid migrate rekey` (encryption at rest K4b) from the command line.
//! The rekey itself is tested on both engines in corvid-driver's
//! `tables_sealed_columns.rs`; these check what the command reports when
//! there is nothing to move.

use std::process::Command;

fn rekey(source: &str) -> (bool, String) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("app.cor");
    std::fs::write(&path, source).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_corvid")).args(["migrate", "rekey"]).arg(&path).current_dir(dir.path()).output().unwrap();
    (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

#[test]
fn rekey_reports_a_database_with_no_previous_key() {
    let (ok, out) = rekey(
        r#"
database billing:
    engine: sqlite
    location: "billing.sqlite"
    encryption: key(secret("CORVID_TEST_REKEY_CLI_KEY"))

table Customer:
    key id: Int
    stripe_key: Secret
"#,
    );
    assert!(ok, "{out}");
    assert!(out.contains("table `Customer`") && out.contains("declares no `previous:` key"), "{out}");
}

#[test]
fn rekey_reports_a_program_with_nothing_sealed() {
    let (ok, out) = rekey(
        r#"
database library:
    engine: sqlite
    location: "library.sqlite"

table Shelf:
    key id: Int
    title: String
"#,
    );
    assert!(ok, "{out}");
    assert!(out.contains("no table with `Secret` columns"), "{out}");
}
