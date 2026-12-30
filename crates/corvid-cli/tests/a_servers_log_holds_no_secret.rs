//! What `corvid serve` writes to its log holds no secret the process
//! knows. A log is read and shared, and an error quotes what it was given:
//! an address, a path, a provider's answer. Only the line for a failed
//! request once had its secrets replaced; every other line printed the
//! error as it was.

use std::path::{Path, PathBuf};
use std::process::Command;

const SECRET: &str = "fake-token-inside-a-path";

/// A line written as the server starts, with a secret in the error it
/// quotes: the folder for traces cannot be made, and its path holds the
/// value of a variable named like a secret.
#[test]
fn an_error_that_quotes_a_secret_is_logged_without_it() {
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    std::fs::write(
        dir.join("main.cor"),
        "traces:\n    location: env(\"CORVID_TEST_TRACE_DIR\")\n    keep: 24 hours\n\nserver app:\n    timeout: 30s\n\n    route GET \"/hello\" -> json String requires anyone:\n        return \"hello\"\n",
    )
    .unwrap();
    // A folder cannot be made inside a file.
    std::fs::write(dir.join("a-file"), "").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(["serve", "main.cor", "--listen", "127.0.0.1:0"])
        .current_dir(dir)
        .env("CORVID_TEST_TRACE_DIR", dir.join("a-file").join(SECRET))
        .env("SHOP_API_TOKEN", SECRET)
        .env_remove("CORVID_TRACE_DISABLE")
        .env_remove("CORVID_TRACE_PATH")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success() && said.contains("records its requests (`traces:`), but"), "the line that quotes the path is written: {said}");
    // The failure does not repeat what it found.
    assert!(!said.contains(SECRET), "a line of the log holds the secret");
    assert!(said.contains("<redacted>"), "{said}");
}

/// Every line the server writes to its error stream goes through `say!`,
/// so a new one cannot print a secret by being written another way.
#[test]
fn no_line_of_the_server_is_written_past_the_one_writer() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = vec![source.join("serve_cmd.rs")];
    let mut folders: Vec<PathBuf> = vec![source.join("serve_cmd"), source.join("serve_auth")];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|kind| kind == "rs") {
                files.push(path);
            }
        }
    }
    let mut past = Vec::new();
    for file in &files {
        for line in std::fs::read_to_string(file).unwrap().lines() {
            // The checker's own findings show the program's source, and are
            // printed before anything is served.
            if line.contains("eprintln!(") || (line.contains("eprint!(") && !line.contains("render_all_pretty")) {
                past.push(format!("{}: {}", file.display(), line.trim()));
            }
        }
    }
    assert!(files.len() > 30, "the server's sources are read: {}", files.len());
    assert!(past.is_empty(), "write these with `say!`, which replaces secrets: {past:#?}");
}
