//! A step on a list's item or a map's value that fails (`laps[0] /= 0` on
//! a `Duration`, a `Decimal` that grows past 38 digits) is a runtime error
//! of the call in a built library, as `corvid run` stops with one. The
//! library once let the runtime end the process that loaded it, since the
//! step ran without telling the runtime that the failure would be tested.

use std::ffi::{c_char, CStr, CString};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use corvid_runtime::{CorvidApprovalRequired, CorvidCallStatus};

const SOURCE: &str = r#"pub extern "c"
agent split(by: Int) -> String:
    start = Instant.from_epoch_milliseconds(0)
    step: Duration = Instant.from_epoch_milliseconds(500) - start
    laps: List<Duration> = [step]
    laps[0] /= by
    return laps[0].to_string()

pub extern "c"
agent listed(by: Int) -> String:
    totals: List<Decimal> = [79228162514264337593543950.335]
    totals[0] *= by
    return totals[0].to_string()

pub extern "c"
agent mapped(by: Int) -> String:
    totals: Map<String, Decimal> = {"ana": 79228162514264337593543950.335}
    totals["ana"] *= by.to_decimal()
    return totals["ana"].unwrap_or(0).to_string()

type Bill:
    rows: List<Int>
    notes: List<String>

pub extern "c"
agent noted(at: Int) -> String:
    words = ["a", "b"]
    words[at] += "x" + at.to_string()
    return words[at]

pub extern "c"
agent keyed(at: Int) -> String:
    words: Map<Int, String> = {1: "a"}
    words[at] += "x" + at.to_string()
    return words[at].unwrap_or("")

pub extern "c"
agent through(at: Int) -> String:
    bills = [Bill([1, 2], ["a", "b"])]
    bills[0].notes[at] += "x" + at.to_string()
    bills[0].rows[at] = 5
    return bills[0].notes[at]
"#;

/// What each agent is called with: one that succeeds, one that fails, and
/// what `corvid run` says of the one that fails.
const CALLS: [(&str, i64, i64, &str); 6] = [
    ("split", 2, 0, "arithmetic error"),
    ("listed", 2, 9_000_000_000_000_000_000, "arithmetic error"),
    ("mapped", 2, 9_000_000_000_000_000_000, "arithmetic error"),
    ("noted", 1, 9, "index 9 out of bounds"),
    ("keyed", 1, 9, "9"),
    ("through", 1, 9, "index 9 out of bounds"),
];

fn text(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

fn corvid(project: &Path, args: &[&str]) -> Output {
    Command::new(PathBuf::from(env!("CARGO_BIN_EXE_corvid"))).args(args).current_dir(project).output().unwrap()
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

/// The status and answer of calling `agent` with `by` in the library.
fn called(library: &libloading::Library, agent: &str, by: i64) -> (CorvidCallStatus, String) {
    call(library, agent, serde_json::json!([by]))
}

/// The status and answer of calling `agent` with `args` in the library.
fn call(library: &libloading::Library, agent: &str, args: serde_json::Value) -> (CorvidCallStatus, String) {
    unsafe {
        type CallAgent = unsafe extern "C" fn(*const c_char, *const c_char, usize, *mut *mut c_char, *mut usize, *mut u64, *mut CorvidApprovalRequired) -> CorvidCallStatus;
        let call_agent: libloading::Symbol<CallAgent> = library.get(b"corvid_call_agent").expect("corvid_call_agent");
        let free_result: libloading::Symbol<unsafe extern "C" fn(*mut c_char)> = library.get(b"corvid_free_result").expect("corvid_free_result");
        let mut result = std::ptr::null_mut();
        let mut result_len = 0usize;
        let mut approval = CorvidApprovalRequired { site_name: std::ptr::null(), predicate_json: std::ptr::null(), args_json: std::ptr::null(), rationale_prompt: std::ptr::null() };
        let name = CString::new(agent).unwrap();
        let args = CString::new(args.to_string()).unwrap();
        let status = call_agent(name.as_ptr(), args.as_ptr(), args.as_bytes().len(), &mut result, &mut result_len, std::ptr::null_mut(), &mut approval);
        let answer = if result.is_null() { String::new() } else { CStr::from_ptr(result).to_string_lossy().into_owned() };
        if !result.is_null() {
            free_result(result);
        }
        (status, answer)
    }
}

#[test]
fn a_failed_step_on_an_item_is_the_calls_error_not_the_hosts_end() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("corvid.toml"), "name = \"laps\"\nversion = \"0.1.0\"\n").unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();

    for (agent, _, failing, said) in CALLS {
        let program = format!("{SOURCE}\nagent main() -> String:\n    return {agent}({failing})\n");
        std::fs::write(dir.path().join("src/main.cor"), program).unwrap();
        let ran = corvid(dir.path(), &["run", "src/main.cor", "--target", "interp"]);
        assert!(!ran.status.success() && text(&ran).contains(said), "{agent}: {}", text(&ran));
    }

    std::fs::write(dir.path().join("src/main.cor"), SOURCE).unwrap();
    let built = corvid(dir.path(), &["build", "src/main.cor", "--target=cdylib"]);
    assert!(built.status.success(), "{}", text(&built));
    let path = dir.path().join("target").join("release").join(shared_library_name("main"));
    let library = unsafe { libloading::Library::new(&path) }.expect("load the library");
    for (agent, works, failing, _) in CALLS {
        let (status, answer) = called(&library, agent, failing);
        assert_eq!(status, CorvidCallStatus::RuntimeError, "{agent}({failing}) is the call's runtime error: {answer}");
        let (status, answer) = called(&library, agent, works);
        assert_eq!(status, CorvidCallStatus::Ok, "{agent}({works}) still runs after a failed call: {answer}");
    }
    std::mem::forget(library);
    failed_arithmetic_on_grounded_numbers_is_the_calls_error();
}

/// A grounded number divided by a grounded zero, as `Grounded<Float>`.
const GROUNDED: &str = r#"effect retrieval:
    data: grounded

prompt score(text: String) -> Grounded<Float> uses retrieval:
    """Score {text}"""

pub extern "c"
agent ratio(a: String, b: String) -> Float:
    top = score(a)
    bottom = score(b)
    r = top / bottom
    return r.unwrap_discarding_sources()
"#;

/// Arithmetic on grounded numbers that fails is the call's runtime error
/// in a built library too, as `corvid run` stops with one: the library
/// once took a grounded answer for one that cannot fail. Run after the
/// other library's calls, since it sets this process's model to a
/// stand-in that only a build for tests accepts.
fn failed_arithmetic_on_grounded_numbers_is_the_calls_error() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("corvid.toml"), "name = \"ratio\"\nversion = \"0.1.0\"\n").unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    let replies = serde_json::json!({ "score": ["0.5", "0.0", "0.5", "0.25"] }).to_string();
    let mocked = |command: &mut Command| {
        command.env("CORVID_TEST_MOCK_LLM", "1").env("CORVID_TEST_MOCK_LLM_REPLIES", &replies).env("CORVID_MODEL", "mock-1");
    };

    let program = format!("{GROUNDED}\nagent main() -> Float:\n    return ratio(\"one\", \"zero\")\n");
    std::fs::write(dir.path().join("src/main.cor"), program).unwrap();
    let mut run = Command::new(env!("CARGO_BIN_EXE_corvid"));
    run.args(["run", "src/main.cor", "--target", "interp"]).current_dir(dir.path());
    mocked(&mut run);
    let ran = run.output().unwrap();
    assert!(!ran.status.success() && text(&ran).contains("arithmetic error"), "{}", text(&ran));

    std::fs::write(dir.path().join("src/main.cor"), GROUNDED).unwrap();
    let built = corvid(dir.path(), &["build", "src/main.cor", "--target=cdylib", "--for-tests"]);
    assert!(built.status.success(), "{}", text(&built));
    let path = dir.path().join("target").join("release").join(shared_library_name("main"));
    // The library's runtime reads its model from this process's
    // environment when it starts, at the first call.
    std::env::set_var("CORVID_TEST_MOCK_LLM", "1");
    std::env::set_var("CORVID_TEST_MOCK_LLM_REPLIES", &replies);
    std::env::set_var("CORVID_MODEL", "mock-1");
    let library = unsafe { libloading::Library::new(&path) }.expect("load the library");
    let (status, answer) = call(&library, "ratio", serde_json::json!(["one", "zero"]));
    assert_eq!(status, CorvidCallStatus::RuntimeError, "0.5 / 0.0 is the call's runtime error: {answer}");
    let (status, answer) = call(&library, "ratio", serde_json::json!(["one", "quarter"]));
    assert_eq!((status, answer.as_str()), (CorvidCallStatus::Ok, "2.0"), "a later call still runs");
    std::mem::forget(library);
}
