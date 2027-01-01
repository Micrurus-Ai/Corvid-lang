//! A library built with `--target=cdylib` asks about its tables at its
//! first call, as `corvid run` asks before it runs the same program: a
//! table missing from its database, or a declaration no migration holds,
//! refuses the call before the agent runs, in `corvid run`'s words under
//! the library's name. The host migrates and calls again, and that call
//! runs.
//!
//! The library reads `migrations/` from its host's working directory, so
//! each test changes into its project folder under one lock.

use corvid_runtime::catalog::{CorvidApprovalRequired, CorvidCallStatus};
use std::ffi::{c_char, CStr, CString};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[path = "support/table_engines.rs"]
mod table_engines;
use table_engines::TestDatabase;

/// Held while a test's host works in its project folder: the working
/// directory is the process's.
static WORKING_DIRECTORY: Mutex<()> = Mutex::new(());

fn program(settings: &str) -> String {
    format!(
        "database board:\n{settings}\n\n\
         table Note in board:\n    key id: Int numbered\n    text: String\n\n\
         pub extern \"c\"\n\
         agent remember(text: String) -> String:\n    note = Note.add(text)\n    return \"note \" + note.id.to_string() + \" \" + note.text\n\n\
         pub extern \"c\"\n\
         agent greet(name: String) -> String:\n    return \"hello \" + name\n"
    )
}

/// The program in a new project folder, and its library built there.
fn project(source: &str) -> (tempfile::TempDir, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("main.cor");
    std::fs::write(&path, source).unwrap();
    let built = corvid_driver::build_target_to_disk(&path, corvid_driver::BuildTarget::Cdylib, false, false, &[], None)
        .expect("the library builds");
    assert!(built.diagnostics.is_empty(), "{:#?}", built.diagnostics);
    let library = built.output_path.expect("a library");
    (dir, path, library)
}

/// What `corvid run` says before it runs the program in `dir`, with its
/// own name taken out, and the program it names in the commands it gives: a
/// library has no source to name, and says the rest in the same words.
fn corvid_run_refusal(source: &str, path: &Path) -> Option<String> {
    let ir = corvid_driver::compile_to_ir_with_config_at_path(source, path, None).unwrap_or_else(|d| panic!("{d:#?}"));
    // `corvid run` asks on a runtime of its own, from outside any other.
    let named = path.display().to_string();
    let (source, path) = (source.to_string(), path.to_path_buf());
    std::thread::spawn(move || corvid_driver::tables_at_start::refusal_before_a_run("corvid run", &ir, &source, &path))
        .join()
        .expect("`corvid run`'s check")
        .map(|refusal| refusal.replace("`corvid run`", "`<name>`").replace(&format!(" --program {named}`"), "`").replace(&format!(" {named}`"), "`"))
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

/// The words of the library's refusal, as its host reads them, with its
/// name taken out.
fn refused(library: &Path, text: Option<String>) -> String {
    let name = library.file_stem().unwrap().to_string_lossy().into_owned();
    let failure: serde_json::Value = serde_json::from_str(&text.unwrap_or_default()).expect("the failure is JSON");
    let text = failure["error"].as_str().expect("the failure's words").to_string();
    assert!(text.starts_with(&format!("`{name}` did not start: ")), "the refusal names the library: {text}");
    text.replace(&format!("`{name}`"), "`<name>`")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_library_whose_table_is_missing_refuses_each_call_until_its_host_migrates() {
    let _held = WORKING_DIRECTORY.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    // The test before this one left in a directory that is gone with it, and
    // a linker may ask where it is.
    std::env::set_current_dir(env!("CARGO_MANIFEST_DIR")).expect("a directory that stays");
    let database = TestDatabase::sqlite();
    let source = program(&database.settings());
    let (dir, path, library) = project(&source);
    std::env::set_current_dir(dir.path()).expect("enter the project");
    let run_said = corvid_run_refusal(&source, &path).expect("`corvid run` refuses a missing table");
    assert!(run_said.contains("table `Note` of database `board` does not exist yet"), "{run_said}");
    unsafe {
        let lib = libloading::Library::new(&library).expect("load the library");
        // Each call is refused, the one that never reaches a table too:
        // the host learns before any of the library's work happens.
        for (agent, args) in [("greet", "[\"ada\"]"), ("remember", "[\"milk\"]")] {
            let (status, text) = call(&lib, agent, args);
            assert_eq!(status, CorvidCallStatus::RuntimeError, "{agent}: {text:?}");
            assert_eq!(refused(&library, text), run_said, "the library refuses in `corvid run`'s words");
        }
        database.migrate_tables_in(&source, dir.path()).await;
        assert_eq!(corvid_run_refusal(&source, &path), None, "`corvid run` starts once migrated");
        assert_eq!(
            call(&lib, "remember", "[\"milk\"]"),
            (CorvidCallStatus::Ok, Some("\"note 1 milk\"".to_string())),
            "the host migrated the database and the next call runs"
        );
        assert_eq!(call(&lib, "greet", "[\"ada\"]"), (CorvidCallStatus::Ok, Some("\"hello ada\"".to_string())));
        std::mem::forget(lib);
    }
    database.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_library_whose_tables_no_migration_holds_refuses_as_corvid_run_does() {
    let _held = WORKING_DIRECTORY.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    // The test before this one left in a directory that is gone with it, and
    // a linker may ask where it is.
    std::env::set_current_dir(env!("CARGO_MANIFEST_DIR")).expect("a directory that stays");
    let database = TestDatabase::sqlite();
    let source = program(&database.settings());
    let (dir, path, library) = project(&source);
    // The tables are in the database, but `migrations/` holds nothing.
    database.create_tables(&source).await;
    std::env::set_current_dir(dir.path()).expect("enter the project");
    let run_said = corvid_run_refusal(&source, &path).expect("`corvid run` refuses a declaration no migration holds");
    unsafe {
        let lib = libloading::Library::new(&library).expect("load the library");
        let (status, text) = call(&lib, "remember", "[\"milk\"]");
        assert_eq!(status, CorvidCallStatus::RuntimeError, "{text:?}");
        assert_eq!(refused(&library, text), run_said, "the library refuses in `corvid run`'s words");
        database.write_migration_in(&source, dir.path());
        assert_eq!(
            call(&lib, "remember", "[\"milk\"]"),
            (CorvidCallStatus::Ok, Some("\"note 1 milk\"".to_string())),
            "a migration written while the library is loaded counts"
        );
        std::mem::forget(lib);
    }
    database.finish().await;
}
