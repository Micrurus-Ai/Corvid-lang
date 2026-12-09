//! `corvid test` reaches the files `corvid run` reaches (market
//! readiness, item 7). A test that wrote and read a file got an error
//! with no file written: the test runtime was built without the
//! project's file root, so every path was refused.

use std::{fs, process::Command};

const SOURCE: &str = r#"import "std:io" use io_read_text, io_write_text

agent round_trip(name: String, text: String) -> Result<String, String>:
    written = io_write_text(name, text)?
    loaded = io_read_text(name)?
    return Ok(loaded.contents)

test a_file_is_written_and_read_back:
    assert round_trip("note.txt", "hello") == Ok("hello")
    assert io_read_text("absent.txt").is_err()
"#;

/// In a project (`corvid new` gives it a file root), a test writes a
/// file under the root and reads it back, and the file is on disk.
#[test]
fn a_test_writes_and_reads_a_file_in_the_projects_root() {
    let dir = tempfile::tempdir().unwrap();
    let cli = env!("CARGO_BIN_EXE_corvid");
    let created = Command::new(cli).current_dir(dir.path()).args(["new", "notes"]).output().unwrap();
    assert!(created.status.success(), "{created:?}");
    let project = dir.path().join("notes");
    fs::write(project.join("src/main.cor"), SOURCE).unwrap();

    let output = Command::new(cli).current_dir(&project).args(["test", "src/main.cor"]).env_remove("CORVID_IO_ROOT").output().unwrap();
    let shown = format!("{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    assert!(output.status.success(), "{shown}");

    // The same program under `corvid run` writes to the same place.
    let written: Vec<_> = walk(&project).into_iter().filter(|path| path.file_name().is_some_and(|name| name == "note.txt")).collect();
    assert_eq!(written.len(), 1, "one note.txt under the project: {written:?}");
    assert_eq!(fs::read_to_string(&written[0]).unwrap(), "hello");
}

/// With no file root configured, a file call in a test is refused as it
/// is under `corvid run`: the call answers an `Err` that names the
/// setting, and nothing is written. (The test report does not show that
/// text yet, because a failed assert shows no values: item 14.)
#[test]
fn a_test_with_no_file_root_is_refused_with_the_setting_named() {
    let dir = tempfile::tempdir().unwrap();
    let source = r#"import "std:io" use io_write_text

agent write() -> String:
    return match io_write_text("note.txt", "hello"):
        Ok(_) -> "written"
        Err(message) -> message

test the_refusal_names_the_setting:
    assert write().contains("[io] root")

test the_call_does_not_succeed:
    assert write() == "written"
"#;
    let path = dir.path().join("main.cor");
    fs::write(&path, source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_corvid")).current_dir(dir.path()).arg("test").arg(&path).env_remove("CORVID_IO_ROOT").output().unwrap();
    let shown = format!("{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    assert!(!output.status.success(), "{shown}");
    assert!(shown.contains("1 passed, 1 failed"), "the refusal names the setting, and the write did not happen: {shown}");
    assert!(!dir.path().join("note.txt").exists());
}

fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(walk(&path));
        } else {
            found.push(path);
        }
    }
    found
}
