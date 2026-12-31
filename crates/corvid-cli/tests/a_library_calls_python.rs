//! A built library calls Python, as the interpreter does
//! (`docs/proposals/a-library-calls-python.md`).
//!
//! One program calls a function in the project's own Python file and one of
//! Python's standard library. `corvid run` calls its agent on the
//! interpreter; a host loads the library `corvid build --target cdylib`
//! makes and calls the same agent, and gets the same answer. The library
//! finds its Python files, its `corvid.toml` and the plugin only beside its
//! own file: the host names no configuration, no plugin and no Python, and
//! runs from a folder the project is not in. A module this machine does not
//! have refuses the call in the words `corvid run` refuses to start with,
//! and a plugin taken from beside the library refuses it naming where it
//! was looked for.
//!
//! Each call is made by a fresh process, the host, so each starts its own
//! Python: this test binary runs itself with `HOST_LIBRARY` set.

use std::ffi::{c_char, CStr, CString};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use corvid_runtime::{CorvidApprovalRequired, CorvidCallStatus};

const PROGRAM: &str = r#"import python "./python/tally" as tally effects: pure:
    fn doubled(value: Int) -> Int

import python "statistics" as stats effects: pure:
    fn median(values: List<Float>) -> Float

pub extern "c"
agent summary(value: Int) -> String:
    return "median " + stats.median([3.0, 1.0, 2.0]).to_string() + ", doubled " + tally.doubled(value).to_string()

agent main() -> String:
    return summary(21)
"#;

const TALLY: &str = "def doubled(value):\n    return value * 2\n";

const ANSWER: &str = "median 2.0, doubled 42";

/// Every setting that would name a Python, a plugin or a configuration for
/// the library: the host names none.
const NAMED: &[&str] = &["PYTHONPATH", "CORVID_PYTHON_PLUGIN", "CORVID_PYTHON_LIBRARY", "CORVID_CONFIG", "CORVID_TRACE_PATH", "CORVID_REPLAY_TRACE_PATH"];

fn project(program: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("main.cor"), program).unwrap();
    fs::create_dir_all(dir.path().join("python")).unwrap();
    fs::write(dir.path().join("python/tally.py"), TALLY).unwrap();
    fs::write(dir.path().join("corvid.toml"), "[python]\nlibrary = \"found\"\n").unwrap();
    dir
}

fn said(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

fn corvid(dir: &Path, args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.args(args).current_dir(dir).stdin(Stdio::null());
    for name in NAMED {
        command.env_remove(name);
    }
    command.output().unwrap()
}

fn shared_library_name(stem: &str) -> String {
    if cfg!(target_os = "macos") {
        format!("lib{stem}.dylib")
    } else if cfg!(windows) {
        format!("{stem}.dll")
    } else {
        format!("lib{stem}.so")
    }
}

/// Build the library, and say where it is and what the build printed.
fn build_library(dir: &Path) -> (PathBuf, String) {
    let built = corvid(dir, &["build", "main.cor", "--target=cdylib"]);
    assert!(built.status.success(), "build: {}", said(&built));
    (dir.join("target").join("release").join(shared_library_name("main")), said(&built))
}

/// What the host's call returned: its status and its answer, or the
/// library's last failure when it refused.
fn host_call(library: &Path) -> Output {
    let elsewhere = tempfile::tempdir().unwrap();
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", "a_host_calls_the_library", "--nocapture", "--test-threads=1"])
        .current_dir(elsewhere.path())
        .stdin(Stdio::null())
        .env("HOST_LIBRARY", library);
    for name in NAMED {
        command.env_remove(name);
    }
    command.output().unwrap()
}

/// The line the host printed: `ok <answer>` or `refused <why>`.
fn host_said(output: &Output) -> String {
    let stdout = String::from_utf8_lossy(&output.stdout);
    stdout
        .lines()
        .find_map(|line| line.split_once("host: ").map(|(_, said)| said))
        .unwrap_or_else(|| panic!("the host printed no answer ({}): {}", output.status, said(output)))
        .to_string()
}

/// What a refused call says: the `error` of the answer the host printed,
/// read as the JSON it is. A Windows path holds backslashes, which the
/// answer's text writes twice.
fn refusal(host_said: &str) -> String {
    let answer = host_said
        .strip_prefix("refused ")
        .and_then(|said| said.split_once(" ["))
        .map(|(_, answer)| answer)
        .unwrap_or_else(|| panic!("the call is refused with an answer: {host_said}"));
    let answer: serde_json::Value = serde_json::Deserializer::from_str(answer)
        .into_iter()
        .next()
        .and_then(Result::ok)
        .unwrap_or_else(|| panic!("the refusal is JSON: {host_said}"));
    let error = answer["error"].as_str().unwrap_or_else(|| panic!("the refusal names its error: {host_said}"));
    error.lines().collect::<Vec<_>>().join(" ")
}

/// The host: load the library `HOST_LIBRARY` names and call `summary(21)`.
/// Does nothing when the test binary runs as itself.
#[test]
fn a_host_calls_the_library() {
    let Some(library) = std::env::var_os("HOST_LIBRARY") else { return };
    unsafe {
        let lib = libloading::Library::new(PathBuf::from(library)).expect("load the library");
        type CallAgent = unsafe extern "C" fn(*const c_char, *const c_char, usize, *mut *mut c_char, *mut usize, *mut u64, *mut CorvidApprovalRequired) -> CorvidCallStatus;
        let call_agent: libloading::Symbol<CallAgent> = lib.get(b"corvid_call_agent").expect("corvid_call_agent");
        let free_result: libloading::Symbol<unsafe extern "C" fn(*mut c_char)> = lib.get(b"corvid_free_result").expect("corvid_free_result");
        type LastFailure = unsafe extern "C" fn(*mut CorvidCallStatus, *mut *mut c_char) -> i32;
        let last_failure: libloading::Symbol<LastFailure> = lib.get(b"corvid_last_failure").expect("corvid_last_failure");
        let mut result = std::ptr::null_mut();
        let mut result_len = 0usize;
        let mut approval = CorvidApprovalRequired { site_name: std::ptr::null(), predicate_json: std::ptr::null(), args_json: std::ptr::null(), rationale_prompt: std::ptr::null() };
        let agent = CString::new("summary").unwrap();
        let args = CString::new("[21]").unwrap();
        let status = call_agent(agent.as_ptr(), args.as_ptr(), args.as_bytes().len(), &mut result, &mut result_len, std::ptr::null_mut(), &mut approval);
        if status == CorvidCallStatus::Ok {
            let answer = CStr::from_ptr(result).to_string_lossy().into_owned();
            free_result(result);
            println!("host: ok {answer}");
        } else {
            let returned = if result.is_null() { String::new() } else { CStr::from_ptr(result).to_string_lossy().into_owned() };
            if !result.is_null() {
                free_result(result);
            }
            let mut failed_status = CorvidCallStatus::Ok;
            let mut message = std::ptr::null_mut();
            last_failure(&mut failed_status, &mut message);
            let why = if message.is_null() { String::new() } else { CStr::from_ptr(message).to_string_lossy().into_owned() };
            if !message.is_null() {
                free_result(message);
            }
            println!("host: refused {status:?} [{}] [{}]", returned.replace('\n', " "), why.replace('\n', " "));
        }
        std::mem::forget(lib);
    }
}

/// A host calling the built library gets the interpreter's answer, with the
/// library's Python, its configuration and the plugin found beside it.
#[test]
fn a_library_gives_the_interpreters_answer_from_python_beside_it() {
    if std::env::var_os("HOST_LIBRARY").is_some() {
        return;
    }
    let dir = project(PROGRAM);
    let root = dir.path();

    let interpreted = corvid(root, &["run", "main.cor", "--target", "interp"]);
    assert!(interpreted.status.success(), "corvid run: {}", said(&interpreted));
    assert!(String::from_utf8_lossy(&interpreted.stdout).contains(ANSWER), "corvid run: {}", said(&interpreted));

    let (library, printed) = build_library(root);
    let beside = library.parent().unwrap();
    assert!(beside.join("python/tally.py").is_file(), "the project's Python file is beside the library");
    assert!(beside.join("corvid.toml").is_file(), "the configuration is beside the library");
    assert!(printed.contains("placed beside the library"), "the build says where it placed the plugin: {printed}");
    assert!(printed.contains("the installed module `statistics`"), "the build lists what the machine needs: {printed}");

    // The project is gone: the library has only what is beside it.
    fs::remove_file(root.join("python/tally.py")).unwrap();
    fs::remove_file(root.join("corvid.toml")).unwrap();
    let called = host_call(&library);
    assert_eq!(host_said(&called), format!("ok {ANSWER:?}"), "the library gives the interpreter's answer: {}", said(&called));
}

/// A module this machine does not have refuses the library's call in the
/// words `corvid run` refuses to start with, and a plugin taken from beside
/// the library refuses it, though one is in the folder cargo built this
/// test into: a library looks only beside itself.
#[test]
fn a_library_refuses_its_call_in_the_start_checks_words() {
    if std::env::var_os("HOST_LIBRARY").is_some() {
        return;
    }
    let dir = project(&PROGRAM.replace("import python \"statistics\"", "import python \"corvid_no_such_module\""));
    let root = dir.path();
    let interpreted = corvid(root, &["run", "main.cor", "--target", "interp"]);
    let stderr = String::from_utf8_lossy(&interpreted.stderr);
    let (_, words) = stderr.split_once("cannot start: ").unwrap_or_else(|| panic!("corvid run refuses to start: {}", said(&interpreted)));
    let words = words.trim().replace('\n', " ");
    assert!(words.contains("no module `corvid_no_such_module`"), "{words}");

    let (library, _) = build_library(root);
    let called = host_call(&library);
    let refused = refusal(&host_said(&called));
    assert!(refused.contains(&format!("cannot start: {words}")), "the library refuses in corvid run's words: {refused}\ncorvid run: {words}");

    // The plugin taken away: refused, naming where it was looked for.
    let dir = project(PROGRAM);
    let (library, _) = build_library(dir.path());
    let plugin = fs::read_dir(library.parent().unwrap())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.file_name().is_some_and(|name| name.to_string_lossy().contains("corvid_python")))
        .expect("the plugin is beside the library");
    fs::remove_file(&plugin).unwrap();
    let refused = refusal(&host_said(&host_call(&library)));
    assert!(refused.contains(&plugin.display().to_string()), "the refusal names where the plugin was looked for: {refused}");
    assert!(refused.contains("is not beside the library"), "the refusal says the plugin belongs beside the library: {refused}");
    assert!(!refused.contains("Reinstall Corvid"), "the host has nothing to reinstall: {refused}");
}

/// A static library is linked into its host's own executable, so it has no
/// file of its own to keep its Python beside: the build refuses it by name
/// and says what builds.
#[test]
fn a_static_library_that_imports_python_is_refused_by_name() {
    if std::env::var_os("HOST_LIBRARY").is_some() {
        return;
    }
    let dir = project(PROGRAM);
    let built = corvid(dir.path(), &["build", "main.cor", "--target=staticlib"]);
    assert_eq!(built.status.code(), Some(1), "a static library that imports Python is refused, as a program is: {}", said(&built));
    let words = said(&built);
    assert!(words.contains("a static library cannot call Python yet"), "{words}");
    assert!(words.contains("--target cdylib"), "the refusal says what builds: {words}");
}

/// A library cannot carry its own Python yet: one whose `corvid.toml`
/// declares `[python] bundle` is refused by name, never built with the
/// bundle placed where the library would not look for it.
#[test]
fn a_library_that_declares_a_bundled_python_is_refused_by_name() {
    if std::env::var_os("HOST_LIBRARY").is_some() {
        return;
    }
    let dir = project(PROGRAM);
    std::fs::write(dir.path().join("corvid.toml"), "[python]\nbundle = \"3.12.8\"\n").unwrap();
    let built = corvid(dir.path(), &["build", "main.cor", "--target=cdylib"]);
    assert_eq!(built.status.code(), Some(1), "a library that declares a bundle is refused, as a program is: {}", said(&built));
    let words = said(&built);
    assert!(words.contains("a library cannot carry its own Python yet"), "{words}");
    assert!(words.contains("[python] library"), "the refusal says what builds: {words}");
}

/// A host that is itself Python, loading the library with `ctypes`. When
/// the library opens the very Python the host runs, the two share it and
/// the call gives the interpreter's answer. When it would open another
/// beside the host's, which can crash the host, the call is refused by
/// name and the host keeps running.
const PYTHON_HOST: &str = r#"import ctypes, sys
lib = ctypes.CDLL(sys.argv[1])
lib.corvid_call_agent.restype = ctypes.c_int
lib.corvid_call_agent.argtypes = [ctypes.c_char_p, ctypes.c_char_p, ctypes.c_size_t, ctypes.POINTER(ctypes.c_char_p), ctypes.POINTER(ctypes.c_size_t), ctypes.POINTER(ctypes.c_uint64), ctypes.c_void_p]
lib.corvid_last_failure.restype = ctypes.c_int
lib.corvid_last_failure.argtypes = [ctypes.POINTER(ctypes.c_int), ctypes.POINTER(ctypes.c_char_p)]
result = ctypes.c_char_p()
length = ctypes.c_size_t()
handle = ctypes.c_uint64()
approval = (ctypes.c_void_p * 4)()
args = b"[21]"
status = lib.corvid_call_agent(b"summary", args, len(args), ctypes.byref(result), ctypes.byref(length), ctypes.byref(handle), ctypes.cast(approval, ctypes.c_void_p))
if status == 0:
    print("host: ok " + result.value.decode())
else:
    print("host: refused " + (result.value or b"").decode())
print("host still running")
"#;

/// Where the host's Python keeps its shared library, or nothing when its
/// Python is built into its executable, as most Linux distributions build
/// it. A distribution can ship the shared library and still build Python
/// into `python3` (Ubuntu does), so on Linux the library counts only when
/// the running Python has it loaded, as the runtime's own check sees it.
const SHARED_LIBRARY: &str = r#"import os, sysconfig
name = sysconfig.get_config_var("LDLIBRARY") or ""
path = ""
if sysconfig.get_config_var("PYTHONFRAMEWORK"):
    path = os.path.join(sysconfig.get_config_var("PYTHONFRAMEWORKPREFIX"), name)
elif sysconfig.get_config_var("Py_ENABLE_SHARED"):
    path = os.path.join(sysconfig.get_config_var("LIBDIR"), name)
if path and os.path.exists("/proc/self/maps"):
    with open("/proc/self/maps") as maps:
        if os.path.realpath(path) not in maps.read():
            path = ""
print(path)
"#;

fn host_python() -> Command {
    let mut command = Command::new(if cfg!(windows) { "python" } else { "python3" });
    command.arg("-I").stdin(Stdio::null());
    for name in NAMED {
        command.env_remove(name);
    }
    command
}

#[cfg(unix)]
#[test]
fn a_python_host_shares_its_own_python_and_refuses_another() {
    if std::env::var_os("HOST_LIBRARY").is_some() {
        return;
    }
    let asked = host_python().args(["-c", SHARED_LIBRARY]).output().expect("python3 runs");
    let shared = String::from_utf8_lossy(&asked.stdout).trim().to_string();
    let dir = project(PROGRAM);
    // Declare the host's own Python where it has one to share.
    if !shared.is_empty() {
        fs::write(dir.path().join("corvid.toml"), format!("[python]\nlibrary = {shared:?}\n")).unwrap();
    }
    let (library, _) = build_library(dir.path());
    let scripts = tempfile::tempdir().unwrap();
    let host = scripts.path().join("host.py");
    fs::write(&host, PYTHON_HOST).unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let output = host_python().arg(&host).arg(&library).current_dir(elsewhere.path()).output().expect("python3 runs");
    assert!(output.status.success(), "the Python host keeps running: {}", said(&output));
    assert!(String::from_utf8_lossy(&output.stdout).contains("host still running"), "{}", said(&output));
    let answered = host_said(&output);
    if shared.is_empty() {
        assert!(
            answered.contains("cannot start: this program calls Python, and it is a library loaded by a program that runs another Python already"),
            "a host whose Python is in its executable is refused by name: {answered}"
        );
    } else {
        assert_eq!(answered, format!("ok {ANSWER:?}"), "the library shares the host's Python `{shared}`: {}", said(&output));
    }
}
