//! `corvid generate sdk` writes typed code for each language it names,
//! one command each.
//!
//! The front page says a typed TypeScript client and typed models for
//! Python, Swift and Kotlin come from one command each. The generators
//! have their own tests; this runs the command a reader would type, once
//! per language, and checks that what it writes carries the program's
//! own type.

use std::path::Path;
use std::process::Command;

const PROGRAM: &str = r#"type NewTicket:
    customer: String where len_between(1, 80)
    message: String where len_between(1, 2000)

traces: none

server helpdesk:
    route POST "/tickets" body NewTicket -> json String:
        return body.customer
"#;

/// Everything written under `dir`, as one text.
fn written(dir: &Path) -> String {
    let mut all = String::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            all.push_str(&written(&path));
        } else {
            all.push_str(&std::fs::read_to_string(&path).unwrap_or_default());
        }
    }
    all
}

#[test]
fn one_command_writes_typed_code_for_each_language() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    for (language, file) in [("ts", None), ("python", Some("models.py")), ("swift", Some("Models.swift")), ("kotlin", Some("Models.kt"))] {
        let out = dir.path().join(language);
        let ran = Command::new(env!("CARGO_BIN_EXE_corvid"))
            .args(["generate", "sdk", "main.cor", "--language", language, "--out"])
            .arg(&out)
            .current_dir(dir.path())
            .output()
            .unwrap();
        assert!(
            ran.status.success(),
            "`corvid generate sdk --language {language}` failed:\n{}{}",
            String::from_utf8_lossy(&ran.stdout),
            String::from_utf8_lossy(&ran.stderr)
        );
        if let Some(file) = file {
            assert!(out.join(file).is_file(), "{language}: no {file} in {:?}", std::fs::read_dir(&out).map(|d| d.flatten().map(|e| e.file_name()).collect::<Vec<_>>()));
        }
        let code = written(&out);
        assert!(code.contains("NewTicket"), "{language}: the program's type is not in what was written:\n{code}");
        assert!(code.contains("customer") && code.contains("message"), "{language}: the type's fields are not in what was written:\n{code}");
    }
}

/// The command that writes a client says which action it cannot send a file
/// to, and where the file goes instead. Swift and Kotlin get types and no
/// methods, so there is nothing to say.
#[test]
fn a_client_written_for_an_action_that_takes_a_file_says_so() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), "action keep(photo: Upload<Png>) -> String requires anyone:\n    return \"kept\"\n\ntraces: none\n").unwrap();
    let said = |args: &[&str]| {
        let ran = Command::new(env!("CARGO_BIN_EXE_corvid")).args(args).args(["--out", "out"]).current_dir(dir.path()).output().unwrap();
        let said = String::from_utf8_lossy(&ran.stderr).into_owned();
        assert!(ran.status.success(), "{args:?}: {said}");
        said
    };
    let note = "note: `keep` takes a file, and no server takes a file in an action yet, so the client has no method for it. Take the file in a route, with `body Upload<Format>`";
    for args in [
        &["contract", "ts-client", "main.cor"][..],
        &["generate", "sdk", "main.cor", "--language", "ts"],
        &["generate", "sdk", "main.cor", "--language", "python"],
        &["generate", "frontend", "main.cor"],
    ] {
        assert!(said(args).contains(note), "{args:?}: {}", said(args));
    }
    assert!(!said(&["generate", "sdk", "main.cor", "--language", "swift"]).contains("no method"));
}

#[test]
fn a_language_no_generator_writes_is_refused_by_name() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    let ran = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(["generate", "sdk", "main.cor", "--language", "cobol", "--out", "out"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    let said = format!("{}{}", String::from_utf8_lossy(&ran.stdout), String::from_utf8_lossy(&ran.stderr));
    assert!(!ran.status.success(), "{said}");
    assert!(said.contains("cobol"), "{said}");
}
