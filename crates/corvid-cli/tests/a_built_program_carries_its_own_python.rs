//! A built program carries its own Python: `[python] bundle = "3.12.8"` in
//! `corvid.toml` makes `corvid build` place a standalone Python beside the
//! binary, and the built folder runs, copied somewhere new, with no Python
//! found anywhere else (`docs/proposals/python-in-a-built-program.md`,
//! slice 4).
//!
//! **How no system Python is found.** The built folder is copied to a new
//! place and run with an empty environment: no `PATH` (so no `python3` to
//! ask), no `PYTHONHOME` or `PYTHONPATH`, no `CORVID_PYTHON_LIBRARY` or
//! `CORVID_PYTHON_PLUGIN`, and no `HOME`. The Python function the program
//! calls then reports where Python's standard library was read from and,
//! on Linux, every `libpython` mapped into the process (`/proc/self/maps`);
//! the test holds that each is inside the copied bundle. A system Python's
//! library or standard library would show up there.
//!
//! **Why it is opt-in.** It needs the pinned 21 MB file, and ordinary CI
//! must not depend on the network. It runs when `CORVID_TEST_PYTHON_BUNDLE`
//! names that file (`cpython-3.12.8+20241219-<platform>-install_only_stripped.tar.gz`),
//! and otherwise skips, saying why. The `python-bundle` CI job downloads
//! it once, cached by its hash, and runs this test with
//! `CORVID_REQUIRE_PYTHON_BUNDLE=1`, so there it can only pass or fail. The build is given the
//! file with `--python-from` and `CORVID_OFFLINE=1`, so the test fetches
//! nothing itself.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const PROGRAM: &str = r#"import python "./python/where" as where effects: pure:
    fn loaded() -> String

import python "statistics" as stats effects: pure:
    fn median(values: List<Float>) -> Float

agent main() -> String:
    return where.loaded() + "|median " + stats.median([1.0, 2.0, 3.0]).to_string()
"#;

/// The program's own file: where Python's home and standard library are,
/// and each `libpython` this process has mapped, where the system says.
const WHERE: &str = r#"import os
import statistics
import sys


def loaded():
    libraries = []
    if os.path.exists("/proc/self/maps"):
        with open("/proc/self/maps") as maps:
            libraries = sorted({line.split()[-1] for line in maps if "libpython" in line})
    return ";".join([sys.prefix, statistics.__file__, ",".join(libraries)])
"#;

/// The pinned file for this platform, or why the test cannot run. With
/// `CORVID_REQUIRE_PYTHON_BUNDLE=1`, as the `python-bundle` CI job sets it,
/// a missing file fails the test instead of skipping it.
fn bundle_file() -> Result<PathBuf, String> {
    let found = named_bundle_file();
    if let Err(why) = &found {
        assert!(std::env::var("CORVID_REQUIRE_PYTHON_BUNDLE").as_deref() != Ok("1"), "CORVID_REQUIRE_PYTHON_BUNDLE is set: {why}");
    }
    found
}

fn named_bundle_file() -> Result<PathBuf, String> {
    let named = std::env::var_os("CORVID_TEST_PYTHON_BUNDLE")
        .ok_or("CORVID_TEST_PYTHON_BUNDLE is not set; it names the pinned standalone Python 3.12.8 file for this platform")?;
    let file = PathBuf::from(named);
    if file.is_file() {
        Ok(file)
    } else {
        Err(format!("CORVID_TEST_PYTHON_BUNDLE names `{}`, which is not a file", file.display()))
    }
}

fn said(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

fn project(program: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("main.cor"), program).unwrap();
    fs::create_dir_all(dir.path().join("python")).unwrap();
    fs::write(dir.path().join("python/where.py"), WHERE).unwrap();
    fs::write(dir.path().join("corvid.toml"), "[python]\nbundle = \"3.12.8\"\n").unwrap();
    dir
}

/// `corvid build main.cor --python-from <file>`, offline, with no Python
/// named by this machine's environment.
fn build(dir: &Path, file: &Path) -> Output {
    let cache = dir.join("python-cache");
    Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(["build", "main.cor", "--python-from"])
        .arg(file)
        .current_dir(dir)
        .stdin(Stdio::null())
        .env("CORVID_OFFLINE", "1")
        .env("CORVID_PYTHON_CACHE_DIR", &cache)
        .env_remove("CORVID_PYTHON_PLUGIN")
        .env_remove("CORVID_PYTHON_LIBRARY")
        .env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE")
        .output()
        .unwrap()
}

/// Copy `from` into `to`, keeping symbolic links as links.
fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let (source, target) = (entry.path(), to.join(entry.file_name()));
        let kind = entry.file_type().unwrap();
        if kind.is_symlink() {
            #[cfg(unix)]
            std::os::unix::fs::symlink(fs::read_link(&source).unwrap(), &target).unwrap();
            #[cfg(not(unix))]
            fs::copy(&source, &target).unwrap();
        } else if kind.is_dir() {
            copy_tree(&source, &target);
        } else {
            fs::copy(&source, &target).unwrap();
        }
    }
}

/// The copied build's binary, run from an empty folder with an empty
/// environment.
fn run_alone(build: &Path) -> Output {
    let elsewhere = tempfile::tempdir().unwrap();
    Command::new(build.join("bin").join(if cfg!(windows) { "main.exe" } else { "main" }))
        .current_dir(elsewhere.path())
        .env_clear()
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

#[test]
fn a_built_program_runs_its_bundled_python_with_no_other_python_found() {
    let file = match bundle_file() {
        Ok(file) => file,
        Err(why) => return eprintln!("skipped: {why}"),
    };
    let dir = project(PROGRAM);
    let built = build(dir.path(), &file);
    assert!(built.status.success(), "build: {}", said(&built));
    let printed = said(&built);
    assert!(printed.contains("placed the standalone Python `") && printed.contains("python-3.12.8` beside the binary"), "{printed}");
    assert!(printed.contains("nothing installed: Python 3.12.8 is placed beside `bin/` in `python-3.12.8/`"), "{printed}");
    assert!(!dir.path().join("python-cache").exists(), "a file given with --python-from is not cached or fetched");

    // The whole build folder, copied where the project is not.
    let moved = tempfile::tempdir().unwrap();
    let copied = moved.path().join("bakery");
    copy_tree(&dir.path().join("target"), &copied);
    let bundle = copied.join("python-3.12.8").canonicalize().unwrap();

    let ran = run_alone(&copied);
    assert!(ran.status.success(), "the copied program: {}", said(&ran));
    let answer = String::from_utf8_lossy(&ran.stdout).trim().to_string();
    let (report, median) = answer.split_once("|").unwrap_or_else(|| panic!("{answer}"));
    assert_eq!(median, "median 2.0", "{answer}");
    let parts: Vec<&str> = report.split(';').collect();
    assert_eq!(parts.len(), 3, "{report}");
    let inside = |path: &str| Path::new(path).canonicalize().is_ok_and(|path| path.starts_with(&bundle));
    assert!(inside(parts[0]), "Python's home is the bundle: {report}");
    assert!(inside(parts[1]), "the standard library is the bundle's: {report}");
    if cfg!(target_os = "linux") {
        let libraries: Vec<&str> = parts[2].split(',').filter(|library| !library.is_empty()).collect();
        assert!(!libraries.is_empty(), "libpython is mapped: {report}");
        assert!(libraries.iter().all(|library| inside(library)), "every libpython mapped is the bundle's: {report}");
    }

    // Without its bundle the copied program refuses to start, by name.
    fs::remove_dir_all(copied.join("python-3.12.8")).unwrap();
    let refused = run_alone(&copied);
    assert!(!refused.status.success(), "{}", said(&refused));
    let words = said(&refused);
    assert!(words.contains("cannot start: this program calls Python, and the Python bundled with it, `"), "{words}");
    assert!(words.contains("Build it again with `corvid build`, and copy the whole build folder, with its `python-3.12.8` folder beside `bin/`"), "{words}");
}

/// A program that imports an installed package is refused at build time:
/// the bundle has only Python's standard library until locked packages can
/// be installed into it.
#[test]
fn a_program_that_needs_an_installed_package_is_refused_at_build_time() {
    let file = match bundle_file() {
        Ok(file) => file,
        Err(why) => return eprintln!("skipped: {why}"),
    };
    let program = "import python \"corvid_no_such_package\" as missing effects: pure:\n    fn answer() -> Int\n\nagent main() -> Int:\n    return missing.answer()\n";
    let dir = project(program);
    let built = build(dir.path(), &file);
    assert!(!built.status.success(), "built: {}", said(&built));
    let words = said(&built);
    assert!(words.contains("the bundled Python cannot run this program: this program calls Python"), "{words}");
    assert!(words.contains("no module `corvid_no_such_package`, which the program imports"), "{words}");
    assert!(words.contains("has only Python's standard library for now; installing the program's locked packages into it is planned"), "{words}");
}

/// The same import in a program that never calls it, and only calculates:
/// it ran before, so the build passes for now, and shows the warning the
/// program gives each time it starts.
#[test]
fn a_build_shows_the_warning_for_a_missing_package_nothing_calls() {
    let file = match bundle_file() {
        Ok(file) => file,
        Err(why) => return eprintln!("skipped: {why}"),
    };
    let dir = project("import python \"corvid_no_such_package\" as missing effects: pure:\n    fn answer() -> Int\n\nagent main() -> Int:\n    return 42\n");
    let built = build(dir.path(), &file);
    let words = said(&built);
    assert!(built.status.success(), "{words}");
    let warning = words.lines().find(|line| line.starts_with("warning: ")).unwrap_or_else(|| panic!("no warning: {words}"));
    assert!(warning.contains("no module `corvid_no_such_package`") && warning.contains("2027-06-30"), "{warning}");
    let ran = run_alone(&dir.path().join("target"));
    assert!(ran.status.success() && said(&ran).contains("42") && said(&ran).contains(warning), "{}", said(&ran));
}
