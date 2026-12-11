//! The examples gallery runs (`docs/launch/breadth-test.md`).
//!
//! Each application of the breadth test lives in `examples/` and is run
//! here the way a visitor would run it: the project is copied to an empty
//! directory, its migration is planned and applied, it is served, and it
//! is used over HTTP. A change to the language that breaks one of the
//! applications a visitor is pointed at fails here.

mod serve_support;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const PROVIDER_KEYS: &[&str] = &["ANTHROPIC_API_KEY", "OPENAI_API_KEY", "OPENAI_COMPAT_API_KEY", "GEMINI_API_KEY", "CORVID_ANSWERS", "CORVID_MODEL"];

fn examples() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().and_then(Path::parent).expect("the repository").join("examples")
}

fn copy_into(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_into(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn corvid(dir: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.current_dir(dir);
    for key in PROVIDER_KEYS {
        command.env_remove(key);
    }
    command
}

/// A copy of `examples/<name>` with its tables created.
fn project(name: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    copy_into(&examples().join(name), dir.path());
    for step in [&["check"][..], &["migrate", "plan"][..], &["migrate", "up"][..]] {
        let ran = corvid(dir.path()).args(step).output().unwrap();
        assert!(
            ran.status.success(),
            "{name}: corvid {} failed:\n{}{}",
            step.join(" "),
            String::from_utf8_lossy(&ran.stdout),
            String::from_utf8_lossy(&ran.stderr)
        );
    }
    dir
}

fn post_form(port: u16, path: &str, body: &str) -> (u16, String) {
    let (status, _, page) = serve_support::request_as(port, "POST", path, "application/x-www-form-urlencoded", body, &[]).expect("the request completes");
    (status, page.as_str().map(str::to_string).unwrap_or_else(|| page.to_string()))
}

fn get(port: u16, path: &str) -> String {
    let (status, _, page) = serve_support::request(port, "GET", path, "", &[]).expect("the request completes");
    assert_eq!(status, 200, "GET {path}");
    page.as_str().map(str::to_string).unwrap_or_else(|| page.to_string())
}

#[test]
fn the_expense_tracker_numbers_its_rows_and_adds_money_exactly() {
    let dir = project("expense_tracker");
    let mut command = corvid(dir.path());
    command.args(["serve", "--listen", "127.0.0.1:0"]).stderr(Stdio::null());
    let (mut child, port) = serve_support::serve_on_its_own_port(&mut command);

    let empty = get(port, "/");
    let first = post_form(port, "/expenses", "what=Lunch&amount=12.50&category=Food");
    let second = post_form(port, "/expenses", "what=Train&amount=48.00&category=Travel");
    let not_a_number = post_form(port, "/expenses", "what=Paper&amount=abc&category=Office");
    let no_name = post_form(port, "/expenses", "what=&amount=3&category=Food");
    let page = get(port, "/");
    let _ = child.kill();
    let _ = child.wait();

    assert!(empty.contains("Total: 0"), "{empty}");
    // The table numbers each row.
    assert!(first.0 == 200 && first.1.contains("Added expense 1"), "{first:?}");
    assert!(second.0 == 200 && second.1.contains("Added expense 2"), "{second:?}");
    // An amount that is not a number is the program's own message, and an
    // empty name is refused by the field's rule, with the field named.
    assert!(not_a_number.1.contains("That amount is not a number: abc"), "{not_a_number:?}");
    assert_eq!(no_name.0, 400, "{no_name:?}");
    assert!(no_name.1.contains("what") && no_name.1.contains("1 to 80 characters"), "{no_name:?}");
    // Cents stay exact, and each category has its own total.
    assert!(page.contains("Total: 60.50"), "{page}");
    assert!(page.contains("<td>Food</td><td>$12.50</td>") && page.contains("<td>Travel</td><td>$48.00</td>") && page.contains("<td>Office</td><td>$0.00</td>"), "{page}");
    assert!(page.contains("<td>1</td><td>Lunch</td><td>12.50</td><td>Food</td>"), "{page}");
}
