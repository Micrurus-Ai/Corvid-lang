//! Two imports that write one Python module and function the same way, and
//! are not the same call: `./helper` in two folders is two files, and one
//! function can be declared with two return types. Each import runs what it
//! names, on `corvid run` and in the binary `corvid build` makes, and a
//! recording tells the two apart. Imports that are the same call keep the
//! one name they had.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const MAIN: &str = r#"import "./lib/second" as second
import "./third" as third

import python "./helper" as helper effects: pure:
    fn total(values: List<Int>) -> Int

import python "math" as plain effects: pure:
    fn sqrt(x: Float) -> Float
    fn floor(x: Float) -> Int

import python "math" as careful effects: pure:
    fn sqrt(x: Float) -> Result<Float, String>

agent root_of(x: Float) -> String:
    return match careful.sqrt(x):
        Ok(root) -> root.to_string()
        Err(problem) -> "refused"

agent main() -> String:
    totals = helper.total([1, 2, 3]).to_string() + " " + second.total().to_string()
    roots = plain.sqrt(16.0).to_string() + " " + root_of(-1.0)
    return totals + " " + roots + " " + plain.floor(2.5).to_string() + third.floor().to_string()
"#;

const SECOND: &str = r#"import python "./helper" as helper effects: pure:
    fn total(values: List<Int>) -> Int

public agent total() -> Int:
    return helper.total([1])
"#;

const THIRD: &str = r#"import python "math" as numbers effects: pure:
    fn floor(x: Float) -> Int

public agent floor() -> Int:
    return numbers.floor(3.5)
"#;

const ANSWER: &str = "6 100 4.0 refused 23";

fn write(root: &Path, file: &str, text: &str) {
    let path = root.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "corvid.toml", "[python]\nlibrary = \"found\"\n");
    write(root, "main.cor", MAIN);
    write(root, "third.cor", THIRD);
    write(root, "lib/second.cor", SECOND);
    write(root, "helper.py", "def total(values):\n    return sum(values)\n");
    write(root, "lib/helper.py", "def total(values):\n    return 100\n");
    dir
}

fn without_named_python(mut command: Command) -> Command {
    for name in ["PYTHONPATH", "CORVID_PYTHON_PLUGIN", "CORVID_PYTHON_LIBRARY", "CORVID_TRACE_PATH", "CORVID_REPLAY_TRACE_PATH"] {
        command.env_remove(name);
    }
    command.stdin(Stdio::null());
    command
}

fn corvid(root: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.args(args).current_dir(root).env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE");
    without_named_python(command)
}

fn said(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

fn answered(output: &Output) -> String {
    assert!(output.status.success(), "{}", said(output));
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

/// Build `main.cor` and run the binary from a folder the project is not in.
fn built(root: &Path, python_path: Option<&Path>) -> Output {
    let build = corvid(root, &["build", "main.cor"]).output().unwrap();
    assert!(build.status.success(), "{}", said(&build));
    let elsewhere = tempfile::tempdir().unwrap();
    let mut command = Command::new(root.join("target/bin").join(if cfg!(windows) { "main.exe" } else { "main" }));
    command.current_dir(elsewhere.path());
    let mut command = without_named_python(command);
    if let Some(folder) = python_path {
        command.env("PYTHONPATH", folder);
    }
    command.output().unwrap()
}

#[test]
fn each_import_runs_the_function_it_names_on_both_engines() {
    let dir = project();
    let root = dir.path();
    let live = corvid(root, &["run", "main.cor", "--target", "interp"]).output().unwrap();
    assert_eq!(answered(&live), ANSWER, "corvid run");

    let recording: PathBuf = fs::read_dir(root.join("target/trace")).unwrap().next().expect("a recording").unwrap().path();
    let recorded = fs::read_to_string(&recording).unwrap();
    for name in [
        "\"python:./helper.total as helper in main.cor\"",
        "\"python:./helper.total as helper in lib/second.cor\"",
        "\"python:math.sqrt as plain in main.cor\"",
        "\"python:math.sqrt as careful in main.cor\"",
        // Declared alike in two files, so it is one call.
        "\"python:math.floor\"",
    ] {
        assert!(recorded.contains(name), "{name} in {recorded}");
    }
    let replayed = corvid(root, &["replay", recording.to_str().unwrap()]).output().unwrap();
    assert!(replayed.status.success() && said(&replayed).contains(ANSWER), "{}", said(&replayed));

    // As an earlier release recorded it, when both had the one name.
    let shared = recorded.replace(" as helper in main.cor", "").replace(" as helper in lib/second.cor", "");
    let older = recording.with_file_name("older.jsonl");
    fs::write(&older, shared).unwrap();
    let refused = corvid(root, &["replay", older.to_str().unwrap()]).output().unwrap();
    let told = said(&refused);
    assert!(!refused.status.success() && !told.contains("replay divergence"), "{told}");
    assert!(told.contains("two imports of this program were both called `python:./helper.total`") && told.contains("Record it again"), "{told}");

    assert_eq!(answered(&built(root, None)), ANSWER, "the built binary");
}

/// Two folders whose `helper.py` is one file, by a link. A replay runs no
/// Python and goes on without the files, so a call's name must not depend on
/// where the link leads.
#[test]
fn a_recording_through_a_linked_file_replays_without_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "corvid.toml", "[python]\nlibrary = \"found\"\n");
    let declared = "import python \"./helper\" as helper effects: pure:\n    fn total(values: List<Int>) -> Int\n\n";
    write(root, "main.cor", &format!("import \"./lib/second\" as second\n{declared}agent main() -> Int:\n    return helper.total([1, 2]) + second.total()\n"));
    write(root, "lib/second.cor", &format!("{declared}public agent total() -> Int:\n    return helper.total([4])\n"));
    write(root, "helper.py", "def total(values):\n    return sum(values)\n");
    #[cfg(unix)]
    std::os::unix::fs::symlink("../helper.py", root.join("lib/helper.py")).unwrap();
    // Windows lets only some accounts make a link.
    #[cfg(windows)]
    if let Err(refused) = std::os::windows::fs::symlink_file("..\\helper.py", root.join("lib/helper.py")) {
        eprintln!("not tested: this account may not make a link: {refused}");
        return;
    }
    assert_eq!(answered(&corvid(root, &["run", "main.cor", "--target", "interp"]).output().unwrap()), "7");

    let recording = fs::read_dir(root.join("target/trace")).unwrap().next().expect("a recording").unwrap().path();
    fs::remove_file(root.join("lib/helper.py")).unwrap();
    fs::remove_file(root.join("helper.py")).unwrap();
    let replayed = corvid(root, &["replay", recording.to_str().unwrap()]).output().unwrap();
    assert!(replayed.status.success(), "{}", said(&replayed));
}

/// A module under folders with no `__init__.py`, two deep, as
/// `google.cloud` packages are. The start check finds it as Python does.
/// A module that is not there is still named before the program starts.
#[test]
fn a_module_under_nested_folders_without_an_init_file_is_found() {
    let installed = tempfile::tempdir().unwrap();
    write(installed.path(), "vendor_ns/service/api.py", "def answer():\n    return 42\n");
    write(installed.path(), "whole/__init__.py", "raise RuntimeError('the check runs no code')\n");
    write(installed.path(), "whole/inner/deep.py", "");
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let program = |module: &str| {
        format!("import python \"{module}\" as api effects: pure:\n    fn answer() -> Int\n\nagent main() -> Int:\n    return api.answer()\n")
    };
    write(root, "corvid.toml", "[python]\nlibrary = \"found\"\n");
    let run = |module: &str| {
        write(root, "main.cor", &program(module));
        corvid(root, &["run", "main.cor", "--target", "interp"]).env("PYTHONPATH", installed.path()).output().unwrap()
    };

    assert_eq!(answered(&run("vendor_ns.service.api")), "42", "corvid run");
    assert_eq!(answered(&built(root, Some(installed.path()))), "42", "the built binary");

    let missing = run("vendor_ns.service.gone");
    assert!(!missing.status.success() && said(&missing).contains("cannot start") && said(&missing).contains("vendor_ns.service.gone"), "{}", said(&missing));
    // Found under a package with an `__init__.py` too, whose code runs only
    // at the call.
    let called = run("whole.inner.deep");
    assert!(!called.status.success() && said(&called).contains("the check runs no code") && !said(&called).contains("cannot start"), "{}", said(&called));
}
