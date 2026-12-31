//! Interpreter-vs-compiled-binary parity tests.
//!
//! Every fixture compiles to a native binary, runs it, and compares the
//! binary's stdout (the printed `i64`) to the interpreter's `Value::Int`.
//! If the two tiers disagree on any fixture, the harness fails — that's
//! the oracle property the early async decision defended.
//!
//! Int-only, pure computation, parameter-less entry fixtures
//! agents (the C shim can't pass argv yet). Arithmetic overflow paths
//! assert on stderr + non-zero exit instead of value equality.

use corvid_ir::lower;
use corvid_resolve::resolve;
use corvid_runtime::llm::LlmRequestRef;
use corvid_runtime::{
    LlmAdapter, LlmResponse, ProgrammaticApprover, Runtime, RuntimeError, TokenUsage,
};
use corvid_syntax::{lex, parse_file};
use corvid_types::typecheck;
use corvid_vm::Value;
use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::process::Command;
use std::sync::{Arc, Mutex};

#[path = "parity/route_parameters.rs"]
mod route_parameters;
#[path = "parity/int.rs"]
mod int;
#[path = "parity/bool.rs"]
mod bool;
#[path = "parity/float.rs"]
mod float;
#[path = "parity/float_stops.rs"]
mod float_stops;
#[path = "parity/string.rs"]
mod string;
#[path = "parity/structs.rs"]
mod structs;
#[path = "parity/list.rs"]
mod list;
#[path = "parity/entry.rs"]
mod entry;
#[path = "parity/tool.rs"]
mod tool;
#[path = "parity/prompt.rs"]
mod prompt;
#[path = "parity/batch_prompts.rs"]
mod batch_prompts;
#[path = "parity/method.rs"]
mod method;
#[path = "parity/weak.rs"]
mod weak;
#[path = "parity/typed_json.rs"]
mod typed_json;
#[path = "parity/sumtypes.rs"]
mod sumtypes;
#[path = "parity/evaluation_order.rs"]
mod evaluation_order;
#[path = "parity/text.rs"]
mod text;
#[path = "parity/scalar_harness.rs"]
mod scalar_harness;
#[path = "parity/decimal.rs"]
mod decimal;
#[path = "parity/time.rs"]
mod time;
#[path = "parity/currency.rs"]
mod currency;
#[path = "parity/traces.rs"]
mod traces;
#[path = "parity/crypto.rs"]
mod crypto;
#[path = "parity/parallel.rs"]
mod parallel;
#[path = "parity/fan_out.rs"]
mod fan_out;
#[path = "parity/budget.rs"]
mod budget;
#[path = "parity/loop_ownership.rs"]
mod loop_ownership;
#[path = "parity/text_scalar_maps.rs"]
mod text_scalar_maps;
#[path = "parity/int_and_bool_maps.rs"]
mod int_and_bool_maps;
#[path = "parity/large_maps.rs"]
mod large_maps;
#[path = "parity/citations.rs"]
mod citations;
#[path = "parity/grounded_comparisons.rs"]
mod grounded_comparisons;
#[path = "parity/refinements.rs"]
mod refinements;
#[path = "parity/nested_match.rs"]
mod nested_match;
#[path = "parity/methods_in_arms.rs"]
mod methods_in_arms;
#[path = "parity/maps_in_arms.rs"]
mod maps_in_arms;
#[path = "parity/unwrap_or_of_a_result.rs"]
mod unwrap_or_of_a_result;
#[path = "parity/field_compound_order.rs"]
mod field_compound_order;
#[path = "parity/text_compound.rs"]
mod text_compound;
#[path = "parity/shorthand_fields.rs"]
mod shorthand_fields;
#[path = "parity/functions_in_arms.rs"]
mod functions_in_arms;
#[path = "parity/failures_in_arms.rs"]
mod failures_in_arms;
#[path = "parity/comparison_literals.rs"]
mod comparison_literals;
#[path = "parity/unwrap_or.rs"]
mod unwrap_or;
#[path = "parity/list_contains.rs"]
mod list_contains;
#[path = "parity/list_slice.rs"]
mod list_slice;
#[path = "parity/list_reverse.rs"]
mod list_reverse;
#[path = "parity/list_sort.rs"]
mod list_sort;
#[path = "parity/stream_fan_out.rs"]
mod stream_fan_out;
#[path = "parity/map_remove.rs"]
mod map_remove;
#[path = "parity/number_methods.rs"]
mod number_methods;
#[path = "parity/map_err.rs"]
mod map_err;
#[path = "parity/option_questions.rs"]
mod option_questions;
#[path = "parity/reading_numbers.rs"]
mod reading_numbers;
#[path = "parity/range.rs"]
mod range;
#[path = "parity/caller_actions.rs"]
mod caller_actions;
#[path = "parity/conflicts.rs"]
mod conflicts;
#[path = "parity/function_values.rs"]
mod function_values;
#[path = "parity/outages.rs"]
mod outages;
#[path = "parity/tensors.rs"]
mod tensors;
#[path = "parity/rebinding.rs"]
mod rebinding;
#[path = "parity/later_arms.rs"]
mod later_arms;
#[path = "parity/python_calls.rs"]
mod python_calls;
#[path = "parity/destructuring.rs"]
mod destructuring;

/// Path to the `corvid-test-tools` staticlib. The parity harness links
/// this into every compiled Corvid binary so `#[tool]`-declared mocks
/// are available for fixtures that exercise tool calls (typed tool
/// onwards). Pure-computation fixtures don't call into it — the dead
/// symbols are stripped by the linker.
fn test_tools_lib_path() -> PathBuf {
    corvid_test_paths::linked_test_tools_staticlib()
}

/// The command that runs a compiled fixture. Every run forces a
/// collection after each allocation (`CORVID_GC_TRIGGER=1`), so the
/// cycle collector runs at every point a program allocates. The
/// fixtures are too small to reach the default threshold, which is how
/// a collector that freed live values once passed this whole suite.
fn native_command(bin: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut cmd = Command::new(bin);
    cmd.env("CORVID_GC_TRIGGER", "1");
    cmd
}

/// Run a compiled binary with the leak detector enabled. Returns
/// (stdout, stderr, exit_status). Caller is responsible for verifying
/// stdout / status; this helper handles the env var.
fn run_with_leak_detector(bin: &std::path::Path) -> (String, String, std::process::ExitStatus) {
    let output = crate::native_command(bin)
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .expect("run compiled binary");
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    (stdout, stderr, output.status)
}

/// `bin` run, and how long it took: the least of three launches, after one
/// launch that is not timed. A machine may take far longer to start a
/// program the first time, and on Windows the second too, when several new
/// programs start at once (measured 2026-12-31: up to 6 s, where settled
/// launches took under 1.6 s). A program that really waited in sequence is
/// slow in every launch, so the least of three still shows it.
fn run_timed(bin: &std::path::Path) -> ((String, String, std::process::ExitStatus), std::time::Duration) {
    let _first = run_with_leak_detector(bin);
    (0..3)
        .map(|_| {
            let started = std::time::Instant::now();
            let ran = run_with_leak_detector(bin);
            (ran, started.elapsed())
        })
        .min_by_key(|(_, took)| *took)
        .expect("three runs")
}

/// How long a built program that calls one tool that answers at once
/// takes to start, run and end, timed as [`run_timed`] times. A test that
/// times a built program measures against this, so its bound is about the
/// waiting it holds and not about how fast the machine starts a process.
fn time_to_start_and_end_a_built_program() -> std::time::Duration {
    let ir = ir_of("tool slow_answer(ms: Int) -> Int\n\nagent main() -> Int:\n    return slow_answer(0)\n");
    let tmp = tempfile::tempdir().expect("tempdir");
    let bin = build_native_to_disk(&ir, "corvid_parity_test", &tmp.path().join("prog"), &[test_tools_lib_path().as_path()]).expect("compile + link");
    let ((stdout, stderr, status), took) = run_timed(&bin);
    assert!(status.success() && stdout.trim() == "0", "the program that starts and ends failed: {status:?} {stdout} {stderr}");
    took
}

/// Builds a parity program into a binary, after checking that `corvid build`
/// would build it too. The harness compiles straight to a binary, so
/// without this check a feature could pass its parity tests while
/// `corvid build` refused every program that used it (as `split_by`,
/// `merge` and `ordered_by` were, after native code ran them). Every
/// parity file builds through here; `no_parity_file_builds_around_the_gate`
/// holds that.
fn build_native_to_disk(
    ir: &corvid_ir::IrFile,
    module_name: &str,
    bin_path: &std::path::Path,
    extra_tool_libs: &[&std::path::Path],
) -> Result<std::path::PathBuf, corvid_codegen_cl::CodegenError> {
    // A program linked with a tools library is checked as
    // `corvid build --with-tools-lib` checks it.
    if let Err(reason) = corvid_driver::native_ability_with_tools(ir, !extra_tool_libs.is_empty()) {
        panic!("`corvid build` refuses this parity program, so its parity test proves nothing a developer can build: {reason}");
    }
    // Built for tests: a parity program is started with test switches set.
    corvid_codegen_cl::build_native_to_disk_with(ir, module_name, bin_path, extra_tool_libs, corvid_codegen_cl::BuiltFor::for_tests())
}

/// No parity file calls the code generator's builder itself, which would
/// skip the check [`build_native_to_disk`] makes.
#[test]
fn no_parity_file_builds_around_the_gate() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/parity");
    for entry in std::fs::read_dir(&dir).expect("the parity files") {
        let path = entry.expect("a parity file").path();
        let text = std::fs::read_to_string(&path).expect("readable");
        assert!(
            !text.contains("corvid_codegen_cl::build_native_to_disk") && !text.contains("corvid_codegen_cl::{build_native_to_disk"),
            "{} builds with the code generator's own builder; use `super::build_native_to_disk`, which checks the program as `corvid build` does",
            path.display()
        );
    }
}

fn compile_without_tools_lib(
    ir: &corvid_ir::IrFile,
    bin_path: &std::path::Path,
) -> std::path::PathBuf {
    build_native_to_disk(ir, "corvid_parity_test", bin_path, &[]).expect("compile + link")
}

/// Run a binary with typed tool-return values set via env vars.
/// Each entry maps a Corvid tool name (e.g. `"answer"`) to the Int
/// value the test wants that tool to return. The helper translates
/// the name to the env-var key the test-tools staticlib reads (e.g.
/// `CORVID_TEST_TOOL_ANSWER`).
///
/// Matches the pattern `crates/corvid-test-tools/src/lib.rs` uses:
/// each `#[tool]` there reads its value from `env_i64(...)` during
/// dispatch, so per-fixture env vars tune behaviour without rebuilding.
fn run_with_leak_detector_and_mocks(
    bin: &std::path::Path,
    mocks: &[(&str, i64)],
) -> (String, String, std::process::ExitStatus) {
    let mut cmd = crate::native_command(bin);
    cmd.env("CORVID_DEBUG_ALLOC", "1")
        .env("CORVID_APPROVE_AUTO", "1");
    for (name, value) in mocks {
        let key = tool_env_var_name(name);
        cmd.env(&key, value.to_string());
    }
    let output = cmd.output().expect("run compiled binary");
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    (stdout, stderr, output.status)
}

/// Map a Corvid tool name to the env-var key `corvid-test-tools`
/// reads. Convention: `CORVID_TEST_TOOL_<UPPER(name)>`.
fn tool_env_var_name(tool_name: &str) -> String {
    format!("CORVID_TEST_TOOL_{}", tool_name.to_ascii_uppercase())
}

struct QueuedMockAdapter {
    name: String,
    replies: Mutex<HashMap<String, VecDeque<serde_json::Value>>>,
}

impl QueuedMockAdapter {
    fn new(
        model_name: impl Into<String>,
        replies: HashMap<String, VecDeque<serde_json::Value>>,
    ) -> Self {
        Self {
            name: model_name.into(),
            replies: Mutex::new(replies),
        }
    }
}

impl LlmAdapter for QueuedMockAdapter {
    fn name(&self) -> &str {
        &self.name
    }

    fn handles(&self, model: &str) -> bool {
        model == self.name
    }

    fn call<'a>(
        &'a self,
        req: &'a LlmRequestRef<'a>,
    ) -> Pin<Box<dyn Future<Output = Result<LlmResponse, RuntimeError>> + Send + 'a>> {
        Box::pin(async move {
            let value = {
                let mut replies = self.replies.lock().unwrap();
                replies
                    .get_mut(req.prompt)
                    .and_then(|queue| queue.pop_front())
            }
            .ok_or_else(|| RuntimeError::AdapterFailed {
                adapter: self.name.clone(),
                message: format!("no queued reply registered for prompt `{}`", req.prompt),
            })?;
            Ok(LlmResponse::new(value, TokenUsage::default()))
        })
    }
}

/// Parse `ALLOCS=N` and `RELEASES=N` from the stderr output the shim
/// emits when `CORVID_DEBUG_ALLOC=1`. Asserts they are equal — any
/// mismatch means the codegen forgot a `corvid_release` somewhere.
#[track_caller]
fn assert_no_leaks(stderr: &str, src: &str) {
    let mut allocs: Option<i64> = None;
    let mut releases: Option<i64> = None;
    for line in stderr.lines() {
        if let Some(rest) = line.strip_prefix("ALLOCS=") {
            allocs = rest.trim().parse().ok();
        } else if let Some(rest) = line.strip_prefix("RELEASES=") {
            releases = rest.trim().parse().ok();
        }
    }
    let a = allocs.unwrap_or_else(|| {
        panic!("expected `ALLOCS=N` in stderr, got: {stderr}; src=\n{src}")
    });
    let r = releases.unwrap_or_else(|| {
        panic!("expected `RELEASES=N` in stderr, got: {stderr}; src=\n{src}")
    });
    assert_eq!(
        a, r,
        "leak detected: ALLOCS={a} RELEASES={r} (delta={}); src=\n{src}",
        a - r
    );
}

/// End-to-end pipeline: source → IR → both tiers → assertion.
///
/// `expected` is the `Int` value both tiers should produce.
#[track_caller]
fn assert_parity(src: &str, expected: i64) {
    let ir = ir_of(src);

    // --- Interpreter tier ---
    let runtime = Runtime::builder()
        .approver(Arc::new(ProgrammaticApprover::always_yes()))
        .build();
    let interp_value = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async { corvid_vm::run_agent(&ir, entry_name(&ir), vec![], &runtime).await })
        .expect("interpreter run");

    assert_eq!(
        interp_value,
        Value::Int(expected),
        "interpreter result mismatch for source:\n{src}"
    );

    // --- Compiled binary tier ---
    let tmp = tempfile::tempdir().expect("tempdir");
    let bin_path = tmp.path().join("prog");
    let produced = build_native_to_disk(&ir, "corvid_parity_test", &bin_path, &[test_tools_lib_path().as_path()])
        .expect("compile + link");

    let (stdout, stderr, status) = run_with_leak_detector(&produced);
    assert!(
        status.success(),
        "compiled binary exited non-zero: status={:?} stderr={stderr} stdout={stdout} src=\n{src}",
        status.code()
    );
    let compiled_value: i64 = stdout
        .trim()
        .lines()
        .next()
        .unwrap_or("")
        .parse()
        .unwrap_or_else(|e| panic!("parse stdout `{stdout}` as i64: {e}; src=\n{src}"));
    assert_eq!(
        compiled_value, expected,
        "compiled result mismatch for source:\n{src}\nstderr: {stderr}"
    );
    assert_no_leaks(&stderr, src);
}

/// Like `assert_parity` but for agents that return `Bool`. Interpreter
/// returns `Value::Bool`; the compiled binary's trampoline zero-extends
/// the `I8` to `I64` so stdout prints `0` or `1`.
#[track_caller]
fn assert_parity_bool(src: &str, expected: bool) {
    let ir = ir_of(src);

    let runtime = Runtime::builder()
        .approver(Arc::new(ProgrammaticApprover::always_yes()))
        .build();
    let interp_value = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async { corvid_vm::run_agent(&ir, entry_name(&ir), vec![], &runtime).await })
        .expect("interpreter run");
    assert_eq!(
        interp_value,
        Value::Bool(expected),
        "interpreter result mismatch for source:\n{src}"
    );

    let tmp = tempfile::tempdir().expect("tempdir");
    let bin_path = tmp.path().join("prog");
    let produced = build_native_to_disk(&ir, "corvid_parity_test", &bin_path, &[test_tools_lib_path().as_path()])
        .expect("compile + link");
    let (stdout, stderr, status) = run_with_leak_detector(&produced);
    assert!(
        status.success(),
        "compiled binary exited non-zero: status={:?} stderr={stderr} stdout={stdout} src=\n{src}",
        status.code()
    );
    // Codegen-emitted main prints Bool as "true"/"false"
    // via `corvid_print_bool` (was "1"/"0" via the old shim main).
    // Accept both for resilience against future format tweaks.
    let printed = stdout.trim().lines().next().unwrap_or("");
    let compiled_bool = match printed {
        "true" | "1" => true,
        "false" | "0" => false,
        other => panic!(
            "expected `true` / `false` / `1` / `0` for Bool, got `{other}`; src=\n{src}"
        ),
    };
    assert_eq!(
        compiled_bool, expected,
        "compiled result mismatch for source:\n{src}\nstderr: {stderr}"
    );
    assert_no_leaks(&stderr, src);
}

#[track_caller]
fn assert_parity_bool_without_tools(src: &str, expected: bool) {
    let ir = ir_of(src);

    let runtime = Runtime::builder()
        .approver(Arc::new(ProgrammaticApprover::always_yes()))
        .build();
    let interp_value = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async { corvid_vm::run_agent(&ir, entry_name(&ir), vec![], &runtime).await })
        .expect("interpreter run");
    assert_eq!(
        interp_value,
        Value::Bool(expected),
        "interpreter result mismatch for source:\n{src}"
    );

    let tmp = tempfile::tempdir().expect("tempdir");
    let bin_path = tmp.path().join("prog");
    let produced = compile_without_tools_lib(&ir, &bin_path);
    let (stdout, stderr, status) = run_with_leak_detector(&produced);
    assert!(
        status.success(),
        "compiled binary exited non-zero: status={:?} stderr={stderr} stdout={stdout} src=\n{src}",
        status.code()
    );
    let printed = stdout.trim().lines().next().unwrap_or("");
    let compiled_bool = match printed {
        "true" | "1" => true,
        "false" | "0" => false,
        other => panic!(
            "expected `true` / `false` / `1` / `0` for Bool, got `{other}`; src=\n{src}"
        ),
    };
    assert_eq!(
        compiled_bool, expected,
        "compiled result mismatch for source:\n{src}\nstderr: {stderr}"
    );
    assert_no_leaks(&stderr, src);
}

/// Assert both tiers raise an overflow / divide-by-zero error. Interpreter
/// returns `Err(InterpError { Arithmetic })`; compiled binary exits
/// non-zero with "integer overflow" on stderr.
#[track_caller]
fn assert_parity_overflow(src: &str) {
    let ir = ir_of(src);

    let runtime = Runtime::builder()
        .approver(Arc::new(ProgrammaticApprover::always_yes()))
        .build();
    let interp_err = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async { corvid_vm::run_agent(&ir, entry_name(&ir), vec![], &runtime).await })
        .expect_err("interpreter should raise on overflow / div-zero");
    let msg = format!("{}", interp_err.kind);
    assert!(
        msg.contains("overflow") || msg.contains("division") || msg.contains("modulo"),
        "interpreter error didn't mention overflow / division: {msg}; src=\n{src}"
    );

    let tmp = tempfile::tempdir().expect("tempdir");
    let bin_path = tmp.path().join("prog");
    let produced = build_native_to_disk(&ir, "corvid_parity_test", &bin_path, &[test_tools_lib_path().as_path()])
        .expect("compile + link");
    let output = crate::native_command(&produced).output().expect("run compiled binary");
    assert!(
        !output.status.success(),
        "compiled binary should have exited non-zero on overflow/div-zero: stdout={}",
        String::from_utf8_lossy(&output.stdout),
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    // The compiled program names the cause the interpreter names.
    let cause = msg.rsplit(": ").next().unwrap_or(&msg);
    assert!(
        stderr.contains(&format!("corvid: runtime error: {cause}")),
        "native stderr `{stderr}` does not carry the interpreter's cause `{cause}`; src=\n{src}"
    );
}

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
    if ir.agents.len() == 1 {
        return ir.agents[0].name.as_str();
    }
    ir.agents
        .iter()
        .find(|a| a.name == "main")
        .map(|a| a.name.as_str())
        .expect("multiple agents need a `main`")
}

// ============================================================
// Fixtures
// ============================================================`r`n
