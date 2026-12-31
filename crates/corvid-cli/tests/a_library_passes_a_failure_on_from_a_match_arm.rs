//! `?` in a `match` arm, and in an arm's guard, passes a failure on from
//! the agent that wrote it, in a built library as on the interpreter.
//!
//! A library lifts each arm that can fail into an agent of its own. It
//! once lifted an arm holding `?` as it was, so the `?` ended only the
//! lifted agent: the arm took the failure as its value and the agent went
//! on, and `named("")` gave `Ok(7)` where `corvid run` gives the failure.

use std::ffi::{c_char, CStr, CString};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use corvid_runtime::{CorvidApprovalRequired, CorvidCallStatus};

const SOURCE: &str = r#"agent parsed(text: String) -> Result<Int, String>:
    if text == "":
        return Err("empty")
    return Ok(text.length())

agent named(text: String) -> Result<Int, String>:
    found = Some(text)
    r = match found:
        Some(t) -> Ok(parsed(t)? * 2)
        None -> Ok(0)
    return Ok(7)

agent guarded(text: String) -> Result<Int, String>:
    found = Some(text)
    r = match found:
        Some(t) if parsed(t)? > 1 -> 2
        _ -> 1
    return Ok(r)

pub extern "c"
agent counted(text: String) -> Int:
    return match named(text):
        Ok(n) -> n
        Err(_) -> -1

pub extern "c"
agent checked(text: String) -> Int:
    return match guarded(text):
        Ok(n) -> n
        Err(_) -> -1

agent main() -> String:
    return counted("ab").to_string() + " " + counted("").to_string() + " " + checked("ab").to_string() + " " + checked("a").to_string() + " " + checked("").to_string()
"#;

fn text(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

fn corvid(project: &Path, args: &[&str]) -> Output {
    Command::new(PathBuf::from(env!("CARGO_BIN_EXE_corvid"))).args(args).current_dir(project).output().unwrap()
}

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("corvid.toml"), "name = \"counter\"\nversion = \"0.1.0\"\n").unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src/main.cor"), SOURCE).unwrap();
    dir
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

/// What a built library answers when `agent` is called with `text`.
fn called(library: &Path, agent: &str, text: &str) -> String {
    unsafe {
        let lib = libloading::Library::new(library).expect("load the library");
        type CallAgent = unsafe extern "C" fn(*const c_char, *const c_char, usize, *mut *mut c_char, *mut usize, *mut u64, *mut CorvidApprovalRequired) -> CorvidCallStatus;
        let call_agent: libloading::Symbol<CallAgent> = lib.get(b"corvid_call_agent").expect("corvid_call_agent");
        let free_result: libloading::Symbol<unsafe extern "C" fn(*mut c_char)> = lib.get(b"corvid_free_result").expect("corvid_free_result");
        let mut result = std::ptr::null_mut();
        let mut result_len = 0usize;
        let mut approval = CorvidApprovalRequired { site_name: std::ptr::null(), predicate_json: std::ptr::null(), args_json: std::ptr::null(), rationale_prompt: std::ptr::null() };
        let agent = CString::new(agent).unwrap();
        let args = CString::new(serde_json::json!([text]).to_string()).unwrap();
        let status = call_agent(agent.as_ptr(), args.as_ptr(), args.as_bytes().len(), &mut result, &mut result_len, std::ptr::null_mut(), &mut approval);
        let answer = if result.is_null() { String::new() } else { CStr::from_ptr(result).to_string_lossy().into_owned() };
        if !result.is_null() {
            free_result(result);
        }
        std::mem::forget(lib);
        assert_eq!(status, CorvidCallStatus::Ok, "{answer}");
        answer
    }
}

#[test]
fn a_library_stops_where_the_interpreter_stops() {
    let dir = project();
    let ran = corvid(dir.path(), &["run", "src/main.cor", "--target", "interp"]);
    assert!(ran.status.success(), "{}", text(&ran));
    assert_eq!(String::from_utf8_lossy(&ran.stdout).trim(), "7 -1 2 1 -1", "the interpreter's answer");

    let built = corvid(dir.path(), &["build", "src/main.cor", "--target=cdylib"]);
    assert!(built.status.success(), "{}", text(&built));
    let library = dir.path().join("target").join("release").join(shared_library_name("main"));
    assert_eq!(called(&library, "counted", "ab"), "7", "a success goes on past the `match`");
    assert_eq!(called(&library, "counted", ""), "-1", "a failure passed on from the arm ends `named`, as on the interpreter");
    assert_eq!(called(&library, "checked", "ab"), "2", "a guard that holds runs its arm");
    assert_eq!(called(&library, "checked", "a"), "1", "a guard that does not hold goes on to the next arm");
    assert_eq!(called(&library, "checked", ""), "-1", "a failure passed on from the guard ends `guarded`, as on the interpreter");
}
