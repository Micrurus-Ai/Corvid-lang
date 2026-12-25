//! A native build that refuses a feature tells the person how to run it
//! instead, as a `corvid run ...` command. Each command it names must be one
//! `corvid run` accepts. Sixteen refusals once said `corvid run --tier
//! interp`, a flag `corvid run` does not have.

use std::path::Path;
use std::process::Command;

/// Every `` `corvid run ...` `` command written in the native code
/// generator's sources, without its file argument.
fn suggested_commands() -> Vec<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../corvid-codegen-cl/src");
    let mut found = Vec::new();
    let mut pending = vec![root];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                let text = std::fs::read_to_string(&path).unwrap();
                for (at, _) in text.match_indices("`corvid run --") {
                    let rest = &text[at + 1..];
                    let end = rest.find('`').expect("a closing backtick");
                    found.push(rest[..end].to_string());
                }
            }
        }
    }
    found.sort();
    found.dedup();
    found
}

#[test]
fn every_run_command_a_native_refusal_suggests_is_accepted() {
    let commands = suggested_commands();
    assert!(!commands.is_empty(), "the refusals suggest at least one command");
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), "agent main() -> Int:\n    return 7\n").unwrap();
    for command in commands {
        let args: Vec<&str> = command.split_whitespace().skip(2).collect();
        let output = Command::new(env!("CARGO_BIN_EXE_corvid"))
            .arg("run")
            .args(&args)
            .arg("main.cor")
            .current_dir(dir.path())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "`{command}` is suggested by a native refusal, and `corvid run` refuses it: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
