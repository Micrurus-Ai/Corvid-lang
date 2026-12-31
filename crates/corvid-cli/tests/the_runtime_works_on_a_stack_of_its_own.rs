//! A built program's table write answers whatever stack its start gave
//! it, as `corvid run` does.
//!
//! The runtime's work (a table write, a model call, a tool) is done on a
//! stack of a stated size, switched to on the calling thread
//! (`corvid_runtime::ffi_bridge::work_stack`). Before, it was done on the
//! caller's own stack: a built program under `ulimit -s 1024`, or a host
//! that called a built library from a thread with a small stack, was ended
//! by the system in the middle of a table write and wrote nothing.

use std::ffi::{c_char, CStr, CString};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use corvid_runtime::{CorvidApprovalRequired, CorvidCallStatus};

/// The stack, in kilobytes, the program or the host's thread is given: a
/// quarter of a megabyte. A table write needed more than a megabyte of the
/// caller's stack before.
const SMALL_STACK_KB: usize = 256;

fn source(database: &Path) -> String {
    format!(
        r#"database board:
    engine: sqlite
    location: "{}"

table Card in board:
    key id: Int numbered
    title: String where len_between(1, 40)
    column: String

pub extern "c"
agent add_card(title: String) -> String:
    card = Card.add(title, "To do")
    return "card " + card.id.to_string() + "; " + Card.all().count().to_string() + " cards"

agent main() -> String:
    return add_card("Design")
"#,
        database.display().to_string().replace('\\', "/")
    )
}

fn text(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

fn corvid(project: &Path, args: &[&str]) -> Output {
    Command::new(PathBuf::from(env!("CARGO_BIN_EXE_corvid"))).args(args).current_dir(project).output().unwrap()
}

/// A project whose table is made, with its database in the project.
fn migrated() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("corvid.toml"), "name = \"board\"\nversion = \"0.1.0\"\n").unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src/main.cor"), source(&dir.path().join("board.sqlite"))).unwrap();
    for step in [&["migrate", "plan"][..], &["migrate", "up"][..]] {
        let ran = corvid(dir.path(), step);
        assert!(ran.status.success(), "corvid {}: {}", step.join(" "), text(&ran));
    }
    dir
}

/// What the interpreter answers for a fresh copy of the project.
fn interpreted() -> String {
    let dir = migrated();
    let ran = corvid(dir.path(), &["run", "src/main.cor", "--target", "interp"]);
    assert!(ran.status.success(), "{}", text(&ran));
    String::from_utf8_lossy(&ran.stdout).trim().to_string()
}

/// A built program started with a quarter of a megabyte of stack writes
/// its row and prints what the interpreter prints. On Windows the stack is
/// written into the program by its link, so there is no smaller one to give.
#[cfg(unix)]
#[test]
fn a_built_program_with_a_small_stack_writes_as_the_interpreter_does() {
    let expected = interpreted();
    assert_eq!(expected, "card 1; 1 cards");

    let dir = migrated();
    let built = corvid(dir.path(), &["build", "src/main.cor"]);
    assert!(built.status.success(), "{}", text(&built));
    let program = dir.path().join("target/bin/main");
    let script = format!("ulimit -s {SMALL_STACK_KB} || exit 3; exec \"$0\"");
    let ran = Command::new("sh").arg("-c").arg(script).arg(&program).current_dir(dir.path()).output().unwrap();
    assert!(ran.status.success(), "a built program with {SMALL_STACK_KB} KB of stack: {:?} {}", ran.status, text(&ran));
    assert_eq!(String::from_utf8_lossy(&ran.stdout).trim(), expected);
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

/// A host that calls a built library from a thread with a quarter of a
/// megabyte of stack gets the answer the interpreter gives, on every
/// system.
#[test]
fn a_library_called_from_a_small_thread_writes_as_the_interpreter_does() {
    let expected = interpreted();
    assert_eq!(expected, "card 1; 1 cards");

    let dir = migrated();
    let built = corvid(dir.path(), &["build", "src/main.cor", "--target=cdylib"]);
    assert!(built.status.success(), "{}", text(&built));
    let library = dir.path().join("target").join("release").join(shared_library_name("main"));
    // A library checks its tables at its first call, reading `migrations/`
    // from its host's working directory: this host works in the project.
    std::env::set_current_dir(dir.path()).expect("enter the project");

    let answer = std::thread::Builder::new()
        .stack_size(SMALL_STACK_KB * 1024)
        .spawn(move || unsafe {
            let lib = libloading::Library::new(&library).expect("load the library");
            type CallAgent = unsafe extern "C" fn(*const c_char, *const c_char, usize, *mut *mut c_char, *mut usize, *mut u64, *mut CorvidApprovalRequired) -> CorvidCallStatus;
            let call_agent: libloading::Symbol<CallAgent> = lib.get(b"corvid_call_agent").expect("corvid_call_agent");
            let free_result: libloading::Symbol<unsafe extern "C" fn(*mut c_char)> = lib.get(b"corvid_free_result").expect("corvid_free_result");
            let mut result = std::ptr::null_mut();
            let mut result_len = 0usize;
            let mut approval = CorvidApprovalRequired { site_name: std::ptr::null(), predicate_json: std::ptr::null(), args_json: std::ptr::null(), rationale_prompt: std::ptr::null() };
            let agent = CString::new("add_card").unwrap();
            let args = CString::new("[\"Design\"]").unwrap();
            let status = call_agent(agent.as_ptr(), args.as_ptr(), args.as_bytes().len(), &mut result, &mut result_len, std::ptr::null_mut(), &mut approval);
            let answer = if result.is_null() { String::new() } else { CStr::from_ptr(result).to_string_lossy().into_owned() };
            if !result.is_null() {
                free_result(result);
            }
            std::mem::forget(lib);
            (status, answer)
        })
        .unwrap()
        .join()
        .expect("the host's thread is not ended by the library's work");
    assert_eq!(answer.0, CorvidCallStatus::Ok, "{}", answer.1);
    assert_eq!(answer.1, format!("\"{expected}\""), "the library gives the interpreter's answer");
}
