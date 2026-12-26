//! A program that imports Python, run on the interpreter and as a built
//! binary. Both install the same calls (`corvid_runtime::python_calls`)
//! and reach Python only through `Runtime::call_tool`, so they answer
//! alike: a value, an exception a `Result<T, String>` holds as its `Err`,
//! and a module this machine does not have, refused before the program
//! does any work, in the same words.
//!
//! These are not parity tests. A parity test builds only what `corvid
//! build` builds, and `corvid build` still refuses a program that imports
//! Python, until the build places the plugin and the program's files beside
//! the binary. So the feature is not done: these tests build the binary
//! with the code generator directly and name the plugin cargo built. When
//! `corvid build` builds such a program, they move into the parity suite.

use corvid_ir::lower;
use corvid_resolve::resolve;
use corvid_runtime::{ProgrammaticApprover, Runtime};
use corvid_syntax::{lex, parse_file};
use corvid_types::typecheck;
use corvid_vm::Value;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;

fn ir_of(src: &str) -> corvid_ir::IrFile {
    let tokens = lex(src).expect("lex");
    let (file, perr) = parse_file(&tokens);
    assert!(perr.is_empty(), "parse: {perr:?}");
    let resolved = resolve(&file);
    assert!(resolved.errors.is_empty(), "resolve: {:?}", resolved.errors);
    let checked = typecheck(&file, &resolved);
    assert!(checked.errors.is_empty(), "typecheck: {:?}", checked.errors);
    lower(&file, &resolved, &checked)
}

fn entry_name(ir: &corvid_ir::IrFile) -> &str {
    ir.agents[0].name.as_str()
}

/// The command that runs a built program, collecting after every
/// allocation as the parity suite does.
fn native_command(bin: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut cmd = Command::new(bin);
    cmd.env("CORVID_GC_TRIGGER", "1");
    cmd
}

/// The Python plugin cargo built beside this test, in the profile
/// directory (`target/debug`).
fn plugin() -> PathBuf {
    let exe = std::env::current_exe().expect("the test's own path");
    let profile = exe.ancestors().find(|dir| dir.join(corvid_runtime::python_plugin::plugin_file_name()).is_file());
    profile
        .map(|dir| dir.join(corvid_runtime::python_plugin::plugin_file_name()))
        .expect("the Python plugin is built: `cargo build -p corvid-python`")
}

/// What the interpreter returns for `src`'s entry agent, with its Python
/// calls installed as `corvid run` installs them.
fn interpreted(src: &str) -> Result<Value, String> {
    let ir = ir_of(src);
    std::env::set_var("CORVID_PYTHON_PLUGIN", plugin());
    let runtime = Runtime::builder()
        .approver(Arc::new(ProgrammaticApprover::always_yes()))
        .python_calls(corvid_runtime::python_calls::python_calls_from_ir(&ir))
        .build();
    runtime.check_python_at_start().map_err(|problem| problem.to_string())?;
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async { corvid_vm::run_agent(&ir, entry_name(&ir), vec![], &runtime).await })
        .map_err(|error| error.to_string())
}

/// What the built binary prints, on its output and its error stream, and
/// whether it succeeded.
fn built(src: &str) -> (bool, String, String) {
    let ir = ir_of(src);
    let tmp = tempfile::tempdir().expect("tempdir");
    let produced = corvid_codegen_cl::build_native_to_disk(&ir, "corvid_python_calls", &tmp.path().join("prog"), &[corvid_test_paths::linked_test_tools_staticlib().as_path()])
        .expect("a program that imports Python builds");
    let output = native_command(&produced).env("CORVID_PYTHON_PLUGIN", plugin()).output().expect("run the built binary");
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).trim().to_string(),
        String::from_utf8_lossy(&output.stderr).trim().to_string(),
    )
}

const SQRT: &str = "import python \"math\" as math effects: pure:\n    fn sqrt(x: Float) -> Float\n\nagent f() -> Bool:\n    return math.sqrt(16.0) == 4.0\n";

#[test]
fn a_python_function_answers_alike_on_both_engines() {
    assert_eq!(interpreted(SQRT), Ok(Value::Bool(true)));
    let (succeeded, printed, said) = built(SQRT);
    assert!(succeeded, "{said}");
    assert_eq!(printed, "true", "{said}");
    // The program ends cleanly after the call: Python and its plugin are
    // never unloaded, so nothing crashes or hangs at exit.
    assert!(said.is_empty(), "nothing on the error stream: {said}");
}

/// An exception a `Result<T, String>` holds is its `Err`, with Python's
/// one line, on both engines.
#[test]
fn an_exception_is_the_err_on_both_engines() {
    let src = "import python \"math\" as math effects: pure:\n    fn sqrt(x: Float) -> Result<Float, String>\n\nagent f() -> String:\n    return match math.sqrt(-1.0):\n        Ok(root) -> \"no exception\"\n        Err(problem) -> problem\n";
    let Ok(Value::String(problem)) = interpreted(src) else { panic!("the interpreter answers the exception's words") };
    // Python's one line: its exception's type, then its words, which this
    // machine's Python version decides.
    assert!(problem.starts_with("ValueError: "), "{problem}");
    let (succeeded, printed, said) = built(src);
    assert!(succeeded, "{said}");
    assert_eq!(printed, problem.as_ref(), "{said}");
}

/// A module this machine does not have is refused before the program does
/// any work, naming it, in the same words on both engines.
#[test]
fn a_missing_module_is_refused_at_start_on_both_engines() {
    let src = "import python \"corvid_no_such_module\" as gone effects: pure:\n    fn answer() -> Int\n\nagent f() -> Int:\n    return gone.answer()\n";
    let refused = interpreted(src).expect_err("the interpreter refuses to start");
    let (succeeded, printed, said) = built(src);
    assert!(!succeeded, "the built binary refuses to start: {printed}");
    assert!(printed.is_empty(), "nothing runs: {printed}");
    assert!(said.ends_with(&refused), "the same words: built `{said}`, interpreter `{refused}`");
    assert!(said.contains("corvid_no_such_module"), "{said}");
}
