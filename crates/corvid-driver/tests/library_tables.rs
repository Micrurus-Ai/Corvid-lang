//! A compiled library reads and writes a table's rows as the interpreter
//! does. The same calls run on the interpreter and through the library's C
//! interface (`corvid_call_agent`), each on its own database made by the
//! same migration, and the answers are compared. A library whose table is
//! missing refuses its call before the agent runs
//! (`a_library_checks_its_tables_at_its_first_call.rs`).

use corvid_runtime::catalog::{CorvidApprovalRequired, CorvidCallStatus};
use std::ffi::{c_char, CStr, CString};
use std::path::{Path, PathBuf};

#[path = "support/table_engines.rs"]
mod table_engines;
use table_engines::TestDatabase;

fn program(settings: &str) -> String {
    format!(
        "database board:\n{settings}\n\n\
         table Note in board:\n    key id: Int numbered\n    text: String\n    unique text\n\n\
         pub extern \"c\"\n\
         agent remember(text: String) -> String:\n    return match Note.add(text):\n        Ok(note) -> \"note \" + note.id.to_string() + \" \" + note.text\n        Err(Taken(holder)) -> \"already note \" + holder.id.to_string()\n\n\
         pub extern \"c\"\n\
         agent recall(id: Int) -> String:\n    return match Note.get(id):\n        Some(note) -> note.text + \" r\" + note.revision.to_string()\n        None -> \"nothing\"\n"
    )
}

/// The calls each side makes, in order: the agent and its arguments.
const CALLS: &[(&str, &str)] = &[
    ("remember", "[\"milk\"]"),
    ("remember", "[\"bread\"]"),
    ("remember", "[\"milk\"]"),
    ("recall", "[2]"),
    ("recall", "[9]"),
];

/// Write `source` beside a new directory's `main.cor`.
fn write(source: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("main.cor");
    std::fs::write(&path, source).unwrap();
    (dir, path)
}

/// Each call's answer on the interpreter, as the JSON a host would read,
/// or the error's words.
async fn interpreted(migrated: bool, calls: &[(&str, &str)]) -> Vec<Result<String, String>> {
    let database = TestDatabase::sqlite();
    let source = program(&database.settings());
    if migrated {
        database.create_tables(&source).await;
    }
    let (_dir, path) = write(&source);
    let ir = corvid_driver::compile_to_ir_with_config_at_path(&source, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
    let runtime = corvid_runtime::Runtime::builder().build();
    let mut answers = Vec::new();
    for (agent, args) in calls {
        let args: Vec<serde_json::Value> = serde_json::from_str(args).unwrap();
        let args = args
            .into_iter()
            .map(|arg| match arg {
                serde_json::Value::String(text) => corvid_vm::Value::String(text.into()),
                serde_json::Value::Number(number) => corvid_vm::Value::Int(number.as_i64().unwrap()),
                other => panic!("unexpected argument {other}"),
            })
            .collect();
        let answer = corvid_driver::run_ir_with_runtime(&ir, Some(agent), args, &runtime).await;
        answers.push(match answer {
            Ok(corvid_vm::Value::String(text)) => Ok(serde_json::to_string(&*text).unwrap()),
            Ok(other) => panic!("each agent answers text, not {other:?}"),
            Err(error) => Err(error.to_string()),
        });
    }
    database.finish().await;
    answers
}

/// Build the library for `source` in `dir`.
fn build_library(path: &Path) -> PathBuf {
    let built = corvid_driver::build_target_to_disk(path, corvid_driver::BuildTarget::Cdylib, false, false, &[], None)
        .expect("the library builds");
    assert!(built.diagnostics.is_empty(), "{:#?}", built.diagnostics);
    built.output_path.expect("a library")
}

/// `corvid_call_agent(agent, args)`: its status and result text.
unsafe fn call(lib: &libloading::Library, agent: &str, args: &str) -> (CorvidCallStatus, Option<String>) {
    let call_agent: libloading::Symbol<
        unsafe extern "C" fn(
            *const c_char,
            *const c_char,
            usize,
            *mut *mut c_char,
            *mut usize,
            *mut u64,
            *mut CorvidApprovalRequired,
        ) -> CorvidCallStatus,
    > = unsafe { lib.get(b"corvid_call_agent") }.expect("resolve corvid_call_agent");
    let agent = CString::new(agent).unwrap();
    let args = CString::new(args).unwrap();
    let mut result = std::ptr::null_mut();
    let mut result_len = 0usize;
    let mut approval = CorvidApprovalRequired {
        site_name: std::ptr::null(),
        predicate_json: std::ptr::null(),
        args_json: std::ptr::null(),
        rationale_prompt: std::ptr::null(),
    };
    let status = unsafe {
        call_agent(agent.as_ptr(), args.as_ptr(), args.as_bytes().len(), &mut result, &mut result_len, std::ptr::null_mut(), &mut approval)
    };
    let text = (!result.is_null()).then(|| unsafe { CStr::from_ptr(result) }.to_string_lossy().into_owned());
    (status, text)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_library_reads_and_writes_rows_as_the_interpreter_does() {
    let interpreted = interpreted(true, CALLS).await;
    let database = TestDatabase::sqlite();
    let source = program(&database.settings());
    let (dir, path) = write(&source);
    database.migrate_tables_in(&source, dir.path()).await;
    let library = build_library(&path);
    // The library reads `migrations/` from its host's working directory.
    std::env::set_current_dir(dir.path()).expect("enter the project");
    let mut called = Vec::new();
    unsafe {
        let lib = libloading::Library::new(&library).expect("load the library");
        for (agent, args) in CALLS {
            let (status, text) = call(&lib, agent, args);
            assert_eq!(status, CorvidCallStatus::Ok, "{agent}{args}: {text:?}");
            called.push(Ok(text.expect("a result")));
        }
        std::mem::forget(lib);
    }
    database.finish().await;
    assert_eq!(called, interpreted, "the library answers each call as the interpreter does");
    assert_eq!(
        called,
        ["\"note 1 milk\"", "\"note 2 bread\"", "\"already note 1\"", "\"bread r1\"", "\"nothing\""].map(|answer| Ok(answer.to_string())),
        "the rows each call wrote are there for the next"
    );
}
