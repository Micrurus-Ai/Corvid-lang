//! `import python "./python/crunch"` loads the project's own file, found
//! from the Corvid file that names it, with no `PYTHONPATH`
//! (`docs/proposals/a-programs-own-python-file.md`).
mod serve_support;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

/// A project whose program is in `src/` and imports two files, both called
/// `crunch.py`, in different folders.
const MAIN: &str = r#"import "./more/second" as second

import python "../python/crunch" as crunch effects: pure:
    fn total(values: List<Int>) -> Int

agent main() -> Int:
    return crunch.total([1, 2, 3]) + second.total()

traces:
    location: "runs"
    keep: 24 hours

server sums:
    route GET "/total" -> json Int:
        return main()
"#;

const SECOND: &str = r#"import python "./crunch.py" as crunch effects: pure:
    fn total(values: List<Int>) -> Int

public agent total() -> Int:
    return crunch.total([1])
"#;

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "corvid.toml", "name = \"sums\"\nversion = \"0.1.0\"\n");
    write(root, "src/main.cor", MAIN);
    write(root, "src/more/second.cor", SECOND);
    // `statistics` is Python's own: a project's file uses installed modules.
    write(root, "python/crunch.py", "import statistics\n\ndef total(values):\n    return int(statistics.fmean(values) * len(values))\n");
    write(root, "src/more/crunch.py", "def total(values):\n    return 100\n");
    dir
}

fn write(root: &Path, file: &str, text: &str) {
    let path = root.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn corvid(root: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.args(args).current_dir(root).env_remove("PYTHONPATH").stdin(Stdio::null());
    command
}

fn ran(root: &Path, args: &[&str]) -> Output {
    corvid(root, args).output().unwrap()
}

fn said(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

fn recording(folder: &Path) -> PathBuf {
    fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.extension().is_some_and(|extension| extension == "jsonl"))
        .expect("a recording")
}

fn remove_the_python_files(root: &Path) {
    fs::remove_file(root.join("python/crunch.py")).unwrap();
    fs::remove_file(root.join("src/more/crunch.py")).unwrap();
}

/// What `corvid check` says of a program that must be refused.
fn refused(root: &Path, main: &str) -> String {
    write(root, "src/main.cor", main);
    let checked = ran(root, &["check", "src/main.cor"]);
    assert!(!checked.status.success(), "{}", said(&checked));
    said(&checked)
}

#[test]
fn it_runs_and_its_recording_replays_when_the_files_are_gone() {
    let dir = project();
    let root = dir.path();
    let live = ran(root, &["run", "src/main.cor"]);
    assert!(live.status.success(), "{}", said(&live));
    assert_eq!(String::from_utf8_lossy(&live.stdout).trim(), "106", "each import calls the file it names");

    let trace = recording(&root.join("target/trace"));
    let recorded = fs::read_to_string(&trace).unwrap();
    assert!(recorded.contains("python:../python/crunch.total"), "{recorded}");

    remove_the_python_files(root);
    let replayed = ran(root, &["replay", trace.to_str().unwrap()]);
    assert!(replayed.status.success() && said(&replayed).contains("106"), "{}", said(&replayed));
    let again = ran(root, &["run", "src/main.cor"]);
    assert!(!again.status.success() && said(&again).contains("E0330"), "a live run needs the file: {}", said(&again));
}

#[test]
fn it_is_served_and_a_served_recording_replays_when_the_files_are_gone() {
    let dir = project();
    let root = dir.path();
    let (mut server, port) = serve_support::serve_on_its_own_port(&mut corvid(root, &["serve", "src/main.cor", "--listen", "127.0.0.1:0"]));
    let answers: Vec<_> = (0..2).map(|_| serve_support::request(port, "GET", "/total", "", &[])).collect();
    let _ = server.kill();
    let _ = server.wait();
    for answer in answers {
        let (status, _, body) = answer.expect("an answer");
        assert_eq!((status, body), (200, serde_json::json!(106)));
    }

    let trace = recording(&root.join("runs"));
    remove_the_python_files(root);
    let replayed = ran(root, &["replay", "--source", "src/main.cor", trace.to_str().unwrap()]);
    assert!(replayed.status.success() && said(&replayed).contains("106"), "{}", said(&replayed));
}

#[test]
fn a_missing_file_is_refused_at_check_where_it_is_imported() {
    let dir = project();
    let said = refused(dir.path(), &MAIN.replace("../python/crunch", "../python/crnch"));
    assert!(said.contains("E0330") && said.contains("crnch.py") && said.contains("main.cor:3"), "{said}");

    fs::remove_file(dir.path().join("src/more/crunch.py")).unwrap();
    let said = refused(dir.path(), MAIN);
    assert!(said.contains("E0330") && said.contains("second.cor:1"), "in the module that imports it: {said}");
}

#[test]
fn a_file_outside_the_project_is_refused_whether_or_not_it_exists() {
    let outer = tempfile::tempdir().unwrap();
    write(outer.path(), "outside.py", "def total(values):\n    return 1\n");
    let root = outer.path().join("project");
    write(&root, "corvid.toml", "name = \"sums\"\nversion = \"0.1.0\"\n");
    write(&root, "src/more/second.cor", SECOND);
    write(&root, "src/more/crunch.py", "def total(values):\n    return 100\n");
    for name in ["../../outside", "../../nothing_here"] {
        let said = refused(&root, &MAIN.replace("../python/crunch", name));
        assert!(said.contains("E0344") && said.contains("outside the project"), "{said}");
    }
}

#[test]
fn a_projects_file_never_stands_in_for_an_installed_module() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "math.py", "def gcd(a, b):\n    return -1\n");
    write(
        dir.path(),
        "main.cor",
        r#"import python "math" as installed effects: pure:
    fn gcd(left: Int, right: Int) -> Int

import python "./math" as ours effects: pure:
    fn gcd(left: Int, right: Int) -> Int

agent main() -> List<Int>:
    return [ours.gcd(18, 12), installed.gcd(18, 12)]
"#,
    );
    let live = ran(dir.path(), &["run", "main.cor"]);
    assert!(live.status.success(), "{}", said(&live));
    assert_eq!(String::from_utf8_lossy(&live.stdout).split_whitespace().collect::<String>(), "[-1,6]");
}

#[test]
fn a_file_that_imports_the_file_beside_it_says_what_to_do() {
    let dir = project();
    write(dir.path(), "python/helper.py", "");
    write(dir.path(), "python/crunch.py", "import helper\n\ndef total(values):\n    return 1\n");
    let live = ran(dir.path(), &["run", "src/main.cor"]);
    let said = said(&live);
    assert!(!live.status.success() && said.contains("imports `helper`, a file beside it") && said.contains("install them as a package"), "{said}");
}

#[test]
fn a_web_bundle_carries_the_files() {
    let dir = project();
    let built = ran(dir.path(), &["build", "src/main.cor", "--target", "web"]);
    assert!(built.status.success(), "{}", said(&built));
    let elsewhere = tempfile::tempdir().unwrap();
    tar::Archive::new(fs::File::open(dir.path().join("target/web.tar")).unwrap()).unpack(elsewhere.path()).unwrap();
    let live = ran(elsewhere.path(), &["run", "src/main.cor"]);
    assert_eq!(String::from_utf8_lossy(&live.stdout).trim(), "106", "{}", said(&live));
}

/// A link and the file it leads to are both packaged, so the name the
/// program imports is there.
#[test]
fn a_web_bundle_carries_a_file_that_is_a_link() {
    #[cfg(unix)]
    use std::os::unix::fs::symlink as link_file;
    #[cfg(windows)]
    use std::os::windows::fs::symlink_file as link_file;

    let dir = project();
    let root = dir.path();
    fs::rename(root.join("python/crunch.py"), root.join("python/real.py")).unwrap();
    if let Err(error) = link_file("real.py", root.join("python/crunch.py")) {
        // Windows lets only some accounts make a link.
        assert!(cfg!(windows), "{error}");
        println!("skipped: this account may not make a link ({error})");
        return;
    }
    let built = ran(root, &["build", "src/main.cor", "--target", "web"]);
    assert!(built.status.success(), "{}", said(&built));
    let elsewhere = tempfile::tempdir().unwrap();
    tar::Archive::new(fs::File::open(root.join("target/web.tar")).unwrap()).unpack(elsewhere.path()).unwrap();
    let live = ran(elsewhere.path(), &["run", "src/main.cor"]);
    assert_eq!(String::from_utf8_lossy(&live.stdout).trim(), "106", "{}", said(&live));
}
