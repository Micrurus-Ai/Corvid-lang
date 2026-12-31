//! A program that imports Python, run on the interpreter and as a built
//! binary. Both install the same calls (`corvid_runtime::python_calls`)
//! and reach Python only through `Runtime::call_tool`, so they answer
//! alike: a value, an exception a `Result<T, String>` holds as its `Err`,
//! and a module this machine does not have, refused before the program
//! does any work, in the same words.
//!
//! Each binary is built through the suite's gate (`super::build_native_to_disk`),
//! which refuses what `corvid build` refuses, so what passes here is what a
//! developer can build.

use corvid_runtime::{ProgrammaticApprover, Runtime};
use corvid_vm::Value;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;

use super::ir_of;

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
    built_with(src, &[])
}

/// [`built`], started with `variables` set.
fn built_with(src: &str, variables: &[(&str, &str)]) -> (bool, String, String) {
    let ir = ir_of(src);
    let tmp = tempfile::tempdir().expect("tempdir");
    let produced = super::build_native_to_disk(&ir, "corvid_python_calls", &tmp.path().join("prog"), &[])
        .expect("a program that imports Python builds");
    let output = native_command(&produced).env("CORVID_PYTHON_PLUGIN", plugin()).envs(variables.iter().copied()).output().expect("run the built binary");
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

/// A program that imports a module it never calls, and only calculates.
const UNUSED: &str = "import python \"corvid_no_such_module\" as gone effects: pure:\n    fn answer() -> Int\n\nagent f() -> Int:\n    return 42\n";

/// A missing module nothing calls: the interpreter refuses to start, and a
/// built program, which ran without a word before, warns by name and runs
/// until a release on or after 2027-06-30 refuses it too.
#[test]
fn a_missing_module_nothing_calls_is_said_as_a_built_program_starts() {
    let refused = interpreted(UNUSED).expect_err("the interpreter refuses to start");
    let (succeeded, printed, said) = built(UNUSED);
    assert!(succeeded, "it runs: {said}");
    assert_eq!(printed, "42", "its answer is its own output: {said}");
    assert!(said.starts_with("warning: "), "{said}");
    assert!(said.contains(&refused), "the same words: built `{said}`, interpreter `{refused}`");
    assert!(said.contains("corvid_no_such_module") && said.contains("2027-06-30"), "{said}");
    assert_eq!(said.matches("warning: ").count(), 1, "said once: {said}");
}

/// A module this machine has is not mentioned, called or not.
#[test]
fn a_module_that_is_here_and_not_called_is_not_mentioned() {
    let (succeeded, printed, said) = built(&UNUSED.replace("corvid_no_such_module", "math"));
    assert!(succeeded, "{said}");
    assert_eq!((printed.as_str(), said.as_str()), ("42", ""));
}

/// A replay runs no Python, so it looks for none.
#[test]
fn a_replay_does_not_look_for_a_module_nothing_calls() {
    let (succeeded, printed, said) = built_with(UNUSED, &[("CORVID_REPLAY_TRACE_PATH", "recorded.jsonl")]);
    assert!(succeeded, "{said}");
    assert_eq!((printed.as_str(), said.as_str()), ("42", ""));
}

/// Asked for the check alone, a program ends after it and none of its own
/// code runs, whether it calls its Python or not: no answer, and no trace.
#[test]
fn asked_for_its_check_alone_a_program_does_not_run() {
    let unused = UNUSED.replace("corvid_no_such_module", "math");
    for (what, src, missing) in [("it calls its Python", SQRT, false), ("it does not", &unused, false), ("it does not, and it is missing", UNUSED, true)] {
        // The program records its runs in a folder of this test's own.
        let traces = tempfile::tempdir().unwrap();
        let folder = traces.path().join("traces");
        // The folder also holds the mark of its last clearing, which is no trace.
        let recorded = || std::fs::read_dir(&folder).map_or(0, |files| files.flatten().filter(|file| file.path().extension().is_some_and(|ext| ext == "jsonl")).count());
        let src = format!("{src}\ntraces:\n    location: env(\"CORVID_TEST_TRACE_DIR\")\n    keep: 720 hours\n");
        let kept_in = ("CORVID_TEST_TRACE_DIR", folder.to_str().unwrap());
        let (succeeded, printed, said) = built_with(&src, &[("CORVID_PYTHON_CHECK", "1"), kept_in]);
        assert!(succeeded, "{what}: {said}");
        assert!(printed.is_empty(), "{what}: nothing runs: {printed}");
        assert_eq!(said.contains("corvid_no_such_module"), missing, "{what}: {said}");
        assert_eq!(recorded(), 0, "{what}: a check is no run, so it leaves no trace");
        // Not asked for its check, the program that calls its Python runs,
        // and is recorded there.
        if src.contains("math.sqrt(") {
            let (_, printed, said) = built_with(&src, &[kept_in]);
            assert_eq!((printed.as_str(), recorded()), ("true", 1), "{said}");
            // A check removes its own trace alone: that run's stays, and so
            // does a file the operator named, which holds other runs too.
            assert!(built_with(&src, &[("CORVID_PYTHON_CHECK", "1"), kept_in]).0);
            assert_eq!(recorded(), 1, "the earlier run's trace is kept");
            let named = traces.path().join("named.jsonl");
            let (_, _, said) = built_with(&src, &[kept_in, ("CORVID_TRACE_PATH", named.to_str().unwrap())]);
            let earlier = std::fs::read_to_string(&named).expect(&said);
            assert!(built_with(&src, &[("CORVID_PYTHON_CHECK", "1"), kept_in, ("CORVID_TRACE_PATH", named.to_str().unwrap())]).0);
            assert!(!earlier.is_empty() && std::fs::read_to_string(&named).expect("the named file is kept").starts_with(&earlier), "what it held is kept");
        }
    }
}
