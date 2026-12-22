//! Run the installation guide's verification steps offline, including
//! changing to the directory the guide tells the reader to enter.
#[path = "support/reader_lines.rs"]
mod reader_lines;
use reader_lines::{Fences, Line};
use std::process::Command;

#[test]
fn verify_the_install_with_the_commands_in_the_book() {
    // A Windows checkout may give the page `\r\n` line endings.
    let page = include_str!("../../../docs/book/01-install.md").replace("\r\n", "\n");
    let (_, section) = page
        .split_once("\n## Verify the install\n")
        .expect("install check");
    let section = section.split("\n## ").next().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let mut cwd = tmp.path().to_owned();
    let mut fences = Fences::default();
    let mut steps = Vec::new();
    for line in section.lines() {
        let Line::Code("sh") = fences.read(line) else {
            continue;
        };
        let words: Vec<_> = line.split_whitespace().collect();
        // Never hand the page to a shell. Only these offline operations
        // belong in this exercise. A new step needs a matching check.
        let expected = match words.as_slice() {
            [] => continue,
            ["cd", "hello"] => {
                cwd.push("hello");
                steps.push("cd");
                continue;
            }
            ["corvid", "--version"] => "corvid",
            ["corvid", "doctor"] => "OK ready:",
            ["corvid", "new", "hello"] | ["corvid", "check"] => "",
            ["corvid", "run"] => "Hello, Corvid!",
            _ => panic!("review the new installation step before running it"),
        };
        steps.push(words[1]);
        let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
        command
            .current_dir(&cwd)
            .args(&words[1..])
            .env_clear()
            .env("HOME", tmp.path());
        for key in ["PATH", "SystemRoot", "TEMP", "TMP"] {
            if let Some(value) = std::env::var_os(key) {
                command.env(key, value);
            }
        }
        let output = command.output().expect("run the installed CLI");
        assert!(output.status.success(), "failed at {line}");
        assert!(
            String::from_utf8_lossy(&output.stdout).contains(expected),
            "unexpected result at {line}"
        );
    }
    assert_eq!(steps, ["--version", "doctor", "new", "cd", "check", "run"]);
    assert!(cwd.join("answers/summarize.jsonl").is_file());
}
