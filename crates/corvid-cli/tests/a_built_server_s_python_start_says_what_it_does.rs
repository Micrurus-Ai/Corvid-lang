//! A built server of a program that calls Python says what it is doing
//! before it prepares Python, which can take seconds, so a slow start is not
//! taken for a hung one. It refuses a Python file changed after the build
//! before it opens Python, so the refusal comes at once and is the same
//! whether or not this machine's Python opens.

mod serve_support;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const PROGRAM: &str = r#"effect counts_calls:
    cost: $0.0001

import python "./python/counter" as counter effects: counts_calls:
    fn next() -> Int

traces: none

server counting:
    route GET "/next" -> json Int:
        return counter.next()
"#;

const COUNTER: &str = "count = 0\n\n\ndef next():\n    global count\n    count += 1\n    return count\n";

const PREPARING: &str = "corvid: preparing Python for this program's calls; the server listens once it is ready";

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    fs::create_dir_all(dir.path().join("python")).unwrap();
    fs::write(dir.path().join("python/counter.py"), COUNTER).unwrap();
    fs::write(dir.path().join("corvid.toml"), "[python]\nlibrary = \"found\"\n").unwrap();
    dir
}

fn without_named_python(command: &mut Command) {
    for name in ["PYTHONPATH", "CORVID_PYTHON_PLUGIN", "CORVID_PYTHON_LIBRARY"] {
        command.env_remove(name);
    }
}

/// The copy of `counter.py` the build placed beside the server.
fn placed_counter(dir: &Path) -> PathBuf {
    let mut found = Vec::new();
    let mut folders = vec![dir.join("target")];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
            } else if path.file_name().is_some_and(|name| name == "counter.py") {
                found.push(path);
            }
        }
    }
    assert_eq!(found.len(), 1, "the build placed one copy of counter.py: {found:?}");
    found.remove(0)
}

#[test]
fn a_built_server_says_it_is_preparing_python_before_it_listens() {
    let dir = project();
    let mut command = serve_support::built_server(dir.path());
    without_named_python(&mut command);
    command.stdin(Stdio::null()).stderr(Stdio::piped());
    let (mut server, port) = serve_support::serve_on_its_own_port(&mut command);
    let (status, _, answer) = serve_support::request(port, "GET", "/next", "", &[]).expect("an answer");
    let _ = server.kill();
    let output = server.wait_with_output().unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert_eq!((status, answer), (200, serde_json::json!(1)), "{said}");
    assert_eq!(said.matches(PREPARING).count(), 1, "the server says once that it is preparing Python: {said}");
}

#[test]
fn a_changed_python_file_is_refused_before_python_is_opened() {
    let dir = project();
    let mut command = serve_support::built_server(dir.path());
    fs::write(placed_counter(dir.path()), "def next():\n    return 0\n").unwrap();
    without_named_python(&mut command);
    // No Python opens here: the refusal that names the changed file comes
    // first all the same.
    command.env("CORVID_PYTHON_LIBRARY", dir.path().join("no-python-here.so")).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    let output = command.output().unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{said}");
    assert!(said.contains("counter.py` changed after this program was built; build it again"), "the changed file is named first: {said}");
    assert!(said.contains(PREPARING), "{said}");
}
