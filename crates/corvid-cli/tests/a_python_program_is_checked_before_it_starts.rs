//! A program that calls Python is checked before it does any work: Python,
//! the plugin, and the modules it imports. `corvid serve` refuses to start
//! without them, naming what is missing, instead of failing the first
//! request that calls Python. With everything present it runs and exits
//! cleanly, and a Python fault inside `try ... else` is caught as the
//! outage it is, on this engine as on native code
//! (`docs/proposals/python-in-a-built-program.md`, slice 1).
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const SERVED: &str = r#"import python "statistics" as stats effects: pure:
    fn median(values: List<Float>) -> Float

traces: none

server bakery:
    route GET "/typical" -> json Float:
        return stats.median([1.0, 3.0, 2.0])
"#;

fn plugin_name() -> String {
    format!("{}corvid_python{}", std::env::consts::DLL_PREFIX, std::env::consts::DLL_SUFFIX)
}

/// This build's `corvid`, as a file in a folder with no plugin beside it
/// and no cargo build above it, so the plugin lookup finds nothing.
fn corvid_without_its_plugin(dir: &Path) -> PathBuf {
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let built = Path::new(env!("CARGO_BIN_EXE_corvid"));
    let placed = bin.join(built.file_name().unwrap());
    if fs::hard_link(built, &placed).is_err() {
        fs::copy(built, &placed).unwrap();
    }
    assert!(!dir.join("lib").join(plugin_name()).exists() && !bin.join(plugin_name()).exists());
    placed
}

fn said(output: &std::process::Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

#[test]
fn serve_refuses_to_start_without_the_python_plugin_and_names_it() {
    let dir = tempfile::tempdir().unwrap();
    let corvid = corvid_without_its_plugin(dir.path());
    let project = dir.path().join("app");
    fs::create_dir_all(&project).unwrap();
    fs::write(project.join("main.cor"), SERVED).unwrap();

    let mut server = Command::new(&corvid)
        .args(["serve", "main.cor", "--listen", "127.0.0.1:0"])
        .current_dir(&project)
        .env_remove("CORVID_PYTHON_PLUGIN")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let started = Instant::now();
    while server.try_wait().unwrap().is_none() {
        if started.elapsed() > Duration::from_secs(60) {
            let _ = server.kill();
            let output = server.wait_with_output().unwrap();
            panic!("the server started without the Python plugin: {}", said(&output));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let output = server.wait_with_output().unwrap();
    let said = said(&output);
    assert_eq!(output.status.code(), Some(1), "a refusal to start: {said}");
    assert!(said.contains("main.cor cannot start: this program calls Python, and"), "{said}");
    // A machine with Python is told about the plugin; one without is told
    // about Python first, the step before.
    assert!(
        (said.contains(&format!("the `{}` plugin was not found", plugin_name())) && said.contains("`CORVID_PYTHON_PLUGIN`"))
            || said.contains("no Python 3 shared library was found"),
        "{said}"
    );
    assert!(!said.contains("listening"), "it never listened: {said}");
    // The refusal is the last thing said: nothing crashed on the way out.
    let stderr = String::from_utf8_lossy(&output.stderr);
    let after: Vec<&str> = stderr.lines().skip_while(|line| !line.contains("cannot start:")).skip(1).filter(|line| !line.trim().is_empty()).collect();
    assert!(after.is_empty(), "nothing after the refusal: {stderr}");
}

#[test]
fn a_run_that_calls_python_exits_cleanly() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("main.cor"),
        "import python \"statistics\" as stats effects: pure:\n    fn median(values: List<Float>) -> Float\n\nagent main() -> Float:\n    return stats.median([1.0, 3.0, 2.0])\n",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_corvid")).args(["run", "main.cor"]).current_dir(dir.path()).stdin(Stdio::null()).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "2.0");
    // The one line saying which engine ran it, and nothing else: no crash
    // or hang as Python and its plugin are left loaded at exit.
    let stderr = String::from_utf8_lossy(&output.stderr);
    let others: Vec<&str> =
        stderr.lines().filter(|line| !line.starts_with("↻ running via interpreter:") && !line.trim().is_empty()).collect();
    assert!(others.is_empty(), "nothing else on the error stream at exit: {stderr}");
}

#[test]
fn a_python_fault_inside_try_else_is_caught_as_an_outage() {
    let dir = tempfile::tempdir().unwrap();
    // `math.isqrt(-1)` raises, and `Int` cannot hold an exception: a fault
    // of the call, which `try ... else` catches like any failed tool.
    fs::write(
        dir.path().join("main.cor"),
        "import python \"math\" as m effects: pure:\n    fn isqrt(n: Int) -> Int\n\nagent main() -> Int:\n    return try m.isqrt(-1) else -7\n",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_corvid")).args(["run", "main.cor"]).current_dir(dir.path()).stdin(Stdio::null()).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "-7");
}

#[test]
fn a_missing_module_refuses_the_run_before_it_starts() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("main.cor"),
        "import python \"corvid_no_such_module\" as gone effects: pure:\n    fn f() -> Int\n\nagent main() -> Int:\n    return gone.f()\n",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_corvid")).args(["run", "main.cor"]).current_dir(dir.path()).stdin(Stdio::null()).output().unwrap();
    let said = said(&output);
    assert_eq!(output.status.code(), Some(1), "{said}");
    assert!(said.contains("cannot start: this program calls Python, and the Python it uses ("), "{said}");
    assert!(said.contains("has no module `corvid_no_such_module`, which the program imports"), "{said}");
    assert!(said.contains("-m pip install corvid_no_such_module`"), "{said}");
}
