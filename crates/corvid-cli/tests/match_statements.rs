//! A standalone match may return from the enclosing calculation.
//! Both commands see exactly the same file.
use std::process::Command;

fn paired(source: &str, expected: &str) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("corvid.toml"),
        "name = \"arms\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    std::fs::create_dir(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src/main.cor"), source).unwrap();
    let cli = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_corvid"))
            .current_dir(dir.path())
            .args(args)
            .output()
            .unwrap()
    };
    if source.starts_with("database ") {
        for step in ["plan", "up"] {
            let migrated = cli(&["migrate", step]);
            assert!(migrated.status.success(), "{migrated:?}");
        }
    }
    let format = cli(&["fmt", "--check", "src/main.cor"]);
    assert!(format.status.success(), "{format:?}");
    let run = cli(&["run", "--target", "interp"]);
    let build = cli(&["build"]);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    let binary = dir
        .path()
        .join("target/bin/main")
        .with_extension(std::env::consts::EXE_EXTENSION);
    let native = Command::new(binary)
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(native.status.success(), "{native:?}");
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), expected);
    assert_eq!(native.stdout, run.stdout);
}

#[test]
fn the_selected_arm_returns_the_delivery_charge() {
    paired(
        r#"type Delivery:
    | Collect
    | Courier(distance: Int)

calc fee(delivery: Delivery) -> Int:
    match delivery:
        Collect -> return 0
        Courier(km) ->
            base = 400
            if km > 20:
                return base + 300
            return base + km * 15

agent main() -> Bool:
    return fee(Collect) == 0 and fee(Courier(8)) == 520 and fee(Courier(21)) == 700
"#,
        "true",
    );
}

#[test]
fn a_failed_guard_preserves_the_owned_payload() {
    paired(
        r#"type Parcel:
    | Sent(label: String)
    | Lost

calc label(parcel: Parcel) -> String:
    match parcel:
        Sent(text) if text == "other" -> return "wrong"
        Sent(text) ->
            prefix = "sent: "
            return prefix + text
        Lost -> return "lost"

agent main() -> String:
    return label(Sent("Em" + "ma"))
"#,
        "sent: Emma",
    );
}

fn refuses(source: &str, message: &str) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), source).unwrap();
    let check = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .current_dir(dir.path())
        .args(["check", "main.cor"])
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&check.stderr);
    assert!(
        !check.status.success() && errors.contains(message),
        "{errors}"
    );
}

#[test]
fn a_match_used_as_a_value_still_requires_expressions() {
    refuses("agent main() -> Int:\n    return match true:\n        true -> return 1\n        false -> 2\n", "E0058");
    refuses("agent main() -> Int:\n    return match true:\n        true ->\n            return 1\n        false -> 2\n", "E0059");
}

#[test]
fn every_path_in_a_returning_match_needs_a_result() {
    refuses(
        "agent main() -> Int:\n    match true:\n        true -> return 1\n        false -> 2\n",
        "return on every path",
    );
    refuses("agent main() -> Int:\n    match true:\n        true ->\n            count = 1\n        false -> return 2\n", "return on every path");
}

#[test]
fn a_guard_is_not_coverage_and_a_local_cannot_escape_its_arm() {
    refuses("agent main() -> Int:\n    match true:\n        true if true -> return 1\n        false -> return 0\n", "E0401");
    refuses("agent main() -> Int:\n    match true:\n        true ->\n            extra = 1\n            return extra\n        false -> return extra\n", "undefined name `extra`");
}

#[test]
fn a_failed_guard_does_not_repeat_the_subjects_write() {
    paired(
        r#"database desk:
    engine: sqlite
    location: "desk.sqlite"

table Visit in desk:
    key id: Int numbered
    label: String

agent record_visit() -> Bool:
    seen = Visit.add("here")
    return seen.id > 0

agent choose() -> Int:
    match record_visit():
        true if false -> return 3
        true -> return 1
        false -> return 0

agent main() -> Bool:
    before = Visit.all().count()
    chosen = choose()
    return chosen == 1 and Visit.all().count() == before + 1
"#,
        "true",
    );
}
