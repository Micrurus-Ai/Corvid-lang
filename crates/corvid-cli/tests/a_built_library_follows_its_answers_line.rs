//! A built library answers from its project's recordings, as `corvid run`
//! does.
//!
//! A library reads only the configuration its host names with
//! `CORVID_CONFIG`. When that file says `answers = "recorded"`, the library
//! answers each prompt from the `answers/` beside it, so a host calling the
//! library gets the answer the interpreter gives the same program. Before,
//! a library asked a live model whatever its configuration said
//! (docs/proposals/a-built-program-follows-its-answers-line.md).

use std::ffi::{c_char, CStr, CString};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use corvid_runtime::{CorvidApprovalRequired, CorvidCallStatus};

const PROVIDER_KEYS: &[&str] = &["ANTHROPIC_API_KEY", "OPENAI_API_KEY", "OPENAI_COMPAT_API_KEY", "GEMINI_API_KEY", "GOOGLE_API_KEY"];
const MODEL_SETTINGS: &[&str] = &["CORVID_ANSWERS", "CORVID_TEST_MOCK_LLM", "CORVID_RECORDED_ANSWERS_DIR", "CORVID_UNRECORDED_MODEL", "CORVID_CONFIG"];

const SOURCE: &str = r#"prompt classify_prompt(text: String) -> String:
    """Classify the sentiment of {text}. Reply with positive, negative, or neutral."""

pub extern "c"
agent classify(text: String) -> String:
    return classify_prompt(text)

agent main() -> String:
    return classify("great service")
"#;

/// A hosted model with no key: a call that reaches it fails, so an answer
/// proves it came from the recordings.
const LIVE_MODEL: &str = "claude-haiku-5-5";

fn text(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

fn corvid(project: &Path, args: &[&str]) -> Output {
    let mut command = Command::new(PathBuf::from(env!("CARGO_BIN_EXE_corvid")));
    command.args(args).current_dir(project).env("CORVID_MODEL", LIVE_MODEL);
    for key in PROVIDER_KEYS.iter().chain(MODEL_SETTINGS) {
        command.env_remove(key);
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

#[test]
fn a_library_and_the_interpreter_answer_from_the_same_recordings() {
    let tmp = tempfile::tempdir().unwrap();
    let project = tmp.path();
    std::fs::write(project.join("corvid.toml"), "[models]\nanswers = \"recorded\"\n").unwrap();
    std::fs::create_dir_all(project.join("src")).unwrap();
    std::fs::write(project.join("src/main.cor"), SOURCE).unwrap();
    std::fs::create_dir_all(project.join("answers")).unwrap();
    std::fs::write(
        project.join("answers/classify_prompt.jsonl"),
        "{\"asked\":\"Classify the sentiment of \\\"great service\\\". Reply with positive, negative, or neutral.\",\"answer\":\"positive\"}\n",
    )
    .unwrap();

    let interpreted = corvid(project, &["run", "src/main.cor", "--target", "interp"]);
    assert!(interpreted.status.success(), "{}", text(&interpreted));
    assert!(String::from_utf8_lossy(&interpreted.stdout).contains("positive"), "the interpreter answers from the recordings: {}", text(&interpreted));

    let built = corvid(project, &["build", "src/main.cor", "--target=cdylib"]);
    assert!(built.status.success(), "{}", text(&built));
    let library = project.join("target").join("release").join(shared_library_name("main"));

    // The host names the project's configuration, and a live model with no
    // key, and nothing else.
    for key in PROVIDER_KEYS.iter().chain(MODEL_SETTINGS) {
        std::env::remove_var(key);
    }
    std::env::set_var("CORVID_CONFIG", project.join("corvid.toml"));
    std::env::set_var("CORVID_MODEL", LIVE_MODEL);
    unsafe {
        let lib = libloading::Library::new(&library).expect("load the library");
        type CallAgent = unsafe extern "C" fn(*const c_char, *const c_char, usize, *mut *mut c_char, *mut usize, *mut u64, *mut CorvidApprovalRequired) -> CorvidCallStatus;
        let call_agent: libloading::Symbol<CallAgent> = lib.get(b"corvid_call_agent").expect("corvid_call_agent");
        let free_result: libloading::Symbol<unsafe extern "C" fn(*mut c_char)> = lib.get(b"corvid_free_result").expect("corvid_free_result");
        let mut result = std::ptr::null_mut();
        let mut result_len = 0usize;
        let mut approval = CorvidApprovalRequired { site_name: std::ptr::null(), predicate_json: std::ptr::null(), args_json: std::ptr::null(), rationale_prompt: std::ptr::null() };
        let agent = CString::new("classify").unwrap();
        let args = CString::new("[\"great service\"]").unwrap();
        let status = call_agent(agent.as_ptr(), args.as_ptr(), args.as_bytes().len(), &mut result, &mut result_len, std::ptr::null_mut(), &mut approval);
        let answer = if result.is_null() { String::new() } else { CStr::from_ptr(result).to_string_lossy().into_owned() };
        if !result.is_null() {
            free_result(result);
        }
        assert_eq!(status, CorvidCallStatus::Ok, "the library answers from the recordings: {answer}");
        assert_eq!(answer, "\"positive\"", "the library gives the interpreter's answer");
        std::mem::forget(lib);
    }
}
