//! Run execution — from source path to exit code.
//!
//! `corvid run <file>` picks a tier (auto / native / interpreter),
//! orchestrates the build, and invokes the runtime. Errors from any
//! stage are surfaced as `RunError`. The native tier also feeds a
//! per-binary `CachedNativeBinary` so repeated runs skip recompile.
//!
//! Extracted from `lib.rs` as part of Phase 20i responsibility
//! decomposition (20i-audit-driver-e).

use super::native_cache;
use super::{
    compile_checked_at_path, load_corvid_config_for, load_corvid_config_with_path_for,
    render_all_pretty, run_ir_with_runtime, show_warnings, Diagnostic,
};
use corvid_ir::IrFile;
use corvid_runtime::{
    load_dotenv_walking, HttpEgressPolicy, IoToolPolicy,
    Runtime, StdinApprover,
};
use corvid_runtime::test_switches::{Honoured as HonouredSwitches, MadeFor as TestSwitchesFor};
use corvid_runtime::trace_switch::Recording;
use corvid_vm::{InterpError, Value};
use std::fmt;
use std::path::{Path, PathBuf};

// ------------------------------------------------------------
// Native run: compile + interpret with a Runtime.
// ------------------------------------------------------------

/// Errors `run_with_runtime` and friends can produce.
#[derive(Debug)]
pub enum RunError {
    /// IO failed reading the source file.
    Io { path: PathBuf, error: std::io::Error },
    /// Frontend produced diagnostics; nothing to run.
    Compile(Vec<Diagnostic>),
    /// The IR contains no agents.
    NoAgents,
    /// The caller didn't pick an agent and the program has none to start
    /// with. `said` is `IrFile::no_entry_agent_sentence`, the words native
    /// code and a build give too.
    AmbiguousAgent { said: String },
    /// The named agent doesn't exist in the IR.
    UnknownAgent { name: String, available: Vec<String> },
    /// The caller asked for default args but the agent expects parameters.
    NeedsArgs { agent: String, params: Vec<String> },
    /// The agent picked as the program's entry point returns a
    /// `Secret`, which the runner would print. The checker refuses this
    /// for `main`; this covers a file whose only agent is the entry.
    EntryReturnsSecret { agent: String },
    /// The interpreter aborted.
    Interp(InterpError),
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, error } => write!(f, "cannot read `{}`: {}", path.display(), error),
            Self::Compile(d) => f.write_str(&corvid_ast::counted(d.len(), "compile error")),
            Self::NoAgents => write!(f, "no agents declared in this file"),
            Self::AmbiguousAgent { said } => write!(f, "{said}"),
            Self::UnknownAgent { name, available } => write!(
                f,
                "no agent named `{name}`. available: {}",
                available.join(", ")
            ),
            // The words native code says too.
            Self::NeedsArgs { agent, params } => {
                let names: Vec<&str> = params.iter().map(String::as_str).collect();
                write!(f, "{}", corvid_runtime::command_line_arguments::wrong_count(agent, &names, 0))
            }
            Self::EntryReturnsSecret { agent } => write!(
                f,
                "agent `{agent}` is the program's entry point and returns a `Secret`, which would be printed; return what the secret proves, such as a `Bool`, or call the agent from another agent"
            ),
            Self::Interp(e) => write!(f, "{e}"),
        }
    }
}

impl RunError {
    /// User-facing detail string, suitable for HTTP 500 response
    /// bodies and other operator-facing surfaces where internal
    /// compiler artifacts (IR byte-spans, etc.) leak the
    /// implementation. The default `Display` impl prepends
    /// `[start..end]` to interpreter errors because that anchor is
    /// useful in tracing + dev-time stderr; the HTTP layer should
    /// strip it because clients can't act on a byte-span in source
    /// they don't have. Slice 33Q10 (maintainer-as-reviewer-2026-06-05
    /// P2.2): without this method, a 500 from
    /// `corvid serve` carried bodies like
    /// `{"detail":"[1227..1269] no handler registered for tool ..."}` —
    /// the bracketed range is meaningless to the client.
    pub fn user_facing_detail(&self) -> String {
        match self {
            Self::Interp(e) => e.kind.to_string(),
            other => other.to_string(),
        }
    }
}

impl std::error::Error for RunError {}

/// Which execution tier `corvid run` should use.
///
/// - `Auto` (default): try the native AOT tier; fall back to the
///   interpreter when the program uses features native doesn't support
///   yet (tool calls, prompts, `approve`, Python imports). A one-line
///   stderr message announces the fallback so the user can reason about
///   which tier actually ran.
/// - `Native`: require the native tier. Programs that need the
///   interpreter fail with a clean error naming the missing feature.
/// - `Interpreter`: force the interpreter, even when native would work.
///   Useful for debugging, trace capture, and comparing tiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunTarget {
    Auto,
    Native,
    Interpreter,
}

/// `corvid run <file>` with auto-dispatch — native tier where possible,
/// interpreter fallback with an announced-on-stderr reason otherwise.
/// Equivalent to `run_with_target(path, RunTarget::Auto, None, &[])`.
pub fn run_native(path: &Path) -> Result<u8, anyhow::Error> {
    run_with_target(path, RunTarget::Auto, None, &[], None)
}

/// [`run_with_target`], as `corvid run` was asked for it.
///
/// With `show_engine` (`corvid run --show-engine`) it says on stderr which
/// engine runs the program: one line before the program starts. A run on
/// the interpreter that `corvid run` chose says why with or without it.
///
/// `made_for` is what the run was made for (`corvid run --for-tests` or a
/// plain run): a plain run refuses to start with `CORVID_APPROVE_AUTO`
/// set, and a test run honours it.
pub fn run_showing_engine(
    path: &Path,
    target: RunTarget,
    tools_lib: Option<&Path>,
    args: &[String],
    connector_mode: Option<corvid_ast::ConnectorMode>,
    show_engine: bool,
    made_for: &TestSwitchesFor,
) -> Result<u8, anyhow::Error> {
    run_program(path, target, tools_lib, args, connector_mode, show_engine, made_for)
}

/// `corvid run <file> [--target=...] [--with-tools-lib <path>]`
/// entry point. Dispatches by tier per `target`; when `tools_lib`
/// is `Some`, tool-using programs gain access to the native tier
/// (their tool implementations live in that staticlib). Without a tools_lib, tool calls still route
/// to the interpreter fallback (auto) or hard-fail (native).
///
/// Common setup (env, tracer config) lives in the per-tier helpers
/// since only the interpreter needs the async runtime.
pub fn run_with_target(
    path: &Path,
    target: RunTarget,
    tools_lib: Option<&Path>,
    args: &[String],
    connector_mode: Option<corvid_ast::ConnectorMode>,
) -> Result<u8, anyhow::Error> {
    run_program(path, target, tools_lib, args, connector_mode, false, &TestSwitchesFor::developer_command("corvid run", false))
}

/// Read the `.env` a run of the program at `path` reads: the one beside it
/// or above it, then the one in or above the working directory. A variable
/// already set is kept.
pub fn load_run_environment(path: &Path) {
    if let Some(parent) = path.parent() {
        let _ = load_dotenv_walking(parent);
    }
    let _ = load_dotenv_walking(&std::env::current_dir().unwrap_or_else(|_| Path::new(".").into()));
}

/// The test switches are decided once, here, after the project's `.env`
/// files are read and before anything is compiled, built or started, so
/// the interpreter and native code refuse alike. A run that honours one
/// says so on standard error.
fn run_program(
    path: &Path,
    target: RunTarget,
    tools_lib: Option<&Path>,
    args: &[String],
    connector_mode: Option<corvid_ast::ConnectorMode>,
    show_engine: bool,
    made_for: &TestSwitchesFor,
) -> Result<u8, anyhow::Error> {
    // Env is loaded for both tiers: the native binary may read it via
    // libc `getenv` (the entry shim's leak-counter toggle does), and the
    // interpreter needs API keys from it.
    load_run_environment(path);

    let switches = match corvid_runtime::test_switches::decide(made_for) {
        Ok(switches) => switches,
        Err(refusal) => {
            eprintln!("error: {refusal}");
            return Ok(crate::refused::REFUSED_STATUS);
        }
    };
    switches.say_line_once();
    let switches = &switches;
    // Where the run is recorded, refused here when the environment asks for
    // something unknown: before a program is built or started.
    if let Err(reason) = Recording::from_environment() {
        eprintln!("error: {reason}");
        return Ok(crate::refused::REFUSED_STATUS);
    }

    let source = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: cannot read `{}`: {e}", path.display());
            return Ok(1);
        }
    };
    let config = load_corvid_config_for(path);
    // Compiled as `corvid check` checks it, so the run shows the same
    // warnings on stderr, once, before the program starts or beside the
    // errors that stop it. A warning never stops a run.
    let compile = || compile_checked_at_path(&source, path, config.as_ref());
    let mut compiled = compile();
    if compiled.1.is_none() && crate::package_registry::resolve_missing_for_run(path, &source)? {
        compiled = compile();
    }
    let (checked, ir) = compiled;
    show_warnings(&checked.warnings, path, &source);
    let Some(ir) = ir else {
        eprint!("{}", render_all_pretty(&checked.diagnostics, path, &source));
        return Ok(1);
    };
    // A program with no agent to start with is told so before either tier
    // is chosen, in the words a build gives it, so the interpreter and
    // native code refuse it alike.
    if let Some(said) = ir.no_entry_agent_sentence(Some(path), corvid_ir::StartedBy::Run) {
        eprintln!("error: {said}");
        return Ok(1);
    }
    // A program whose tables are not in its database as declared does not
    // start, in the words `corvid serve` refuses with: asked here, before
    // a tier is chosen, so the interpreter and native code refuse alike
    // and nothing of the program has run.
    if let Some(refusal) = crate::tables_at_start::refusal_before_a_run("corvid run", &ir, &source, path) {
        eprintln!("error: {refusal}");
        return Ok(1);
    }

    // The reason in words, with the agent and line it was found at.
    let mut scan: Result<(), String> =
        crate::native_ability::native_refusal(&ir, tools_lib.is_some()).map_err(|refusal| refusal.describe(&ir, path, &source));
    // The command-line boundary's own rule: an entry agent that takes or
    // returns what native code cannot carry runs on the interpreter.
    if scan.is_ok() {
        if let Some(reason) = corvid_codegen_cl::native_entry_refusal(&ir) {
            scan = Err(crate::native_ability::NotNativeReason::EntryBoundary { reason }.to_string());
        }
    }
    // A machine the code generator cannot build for runs the interpreter.
    if scan.is_ok() {
        if let Some(reason) = corvid_codegen_cl::module::host_native_refusal() {
            scan = Err(crate::native_ability::NotNativeReason::HostNotSupported { reason }.to_string());
        }
    }
    // A built program runs the Python its `corvid.toml` declares, as
    // `corvid build` requires; without the line, the program runs on the
    // interpreter, which uses this machine's Python.
    if scan.is_ok() {
        if let Some(reason) = crate::build::undeclared_python(&ir, config.as_ref()) {
            scan = Err(reason);
        }
    }
    // A connector's mock is a Corvid expression the interpreter evaluates.
    if scan.is_ok() && !ir.connectors.is_empty() && connector_mode == Some(corvid_ast::ConnectorMode::Mock) {
        scan = Err(crate::native_ability::NotNativeReason::ConnectorMockMode.to_string());
    }
    // A Python bundled for the built program is a deployment's choice:
    // `corvid run` keeps the developer's own Python, where their packages
    // are, unless `--target native` asks for the built form.
    if scan.is_ok() && target == RunTarget::Auto {
        if let Some(reason) = crate::build::bundled_for_the_built_program(&ir, config.as_ref()) {
            scan = Err(reason);
        }
    }

    match target {
        RunTarget::Native => match &scan {
            // The author asked for native code, so a program code
            // generation cannot build is refused, never run another way.
            Ok(()) => match run_via_native_tier(path, &source, &ir, tools_lib, args, connector_mode, show_engine, switches) {
                Err(err) => match crate::run_engine::late_refusal(&err) {
                    Some(refusal) => {
                        eprintln!("{}", crate::run_engine::native_refused_line(&crate::run_engine::late_refusal_words(refusal, &ir, &source)));
                        Ok(crate::refused::REFUSED_STATUS)
                    }
                    None => Err(err),
                },
                ran => ran,
            },
            Err(reason) => {
                eprintln!(
                    "error: `--target=native` refused: {reason}. Run without `--target` to fall back to the interpreter."
                );
                Ok(1)
            }
        },
        RunTarget::Interpreter => {
            if show_engine {
                eprintln!("{}", crate::run_engine::INTERPRETER_ASKED_FOR);
            }
            run_via_interpreter_tier(path, &ir, args, connector_mode, switches)
        }
        RunTarget::Auto => match &scan {
            Ok(()) => try_native_then_interpret(path, &source, &ir, tools_lib, args, connector_mode, show_engine, switches),
            Err(reason) => {
                eprintln!("↻ running via interpreter: {reason}");
                run_via_interpreter_tier(path, &ir, args, connector_mode, switches)
            }
        },
    }
}

/// What `corvid run` says when a program's native binary takes more than
/// a moment to make. A first build links the program against the runtime,
/// about ten seconds of nothing on a fresh machine; later runs of the same
/// source reuse the binary and say nothing.
const FIRST_BUILD_NOTE: &str = "↻ building this program's native binary; later runs reuse it";

/// How long a build may take before it is mentioned.
const QUIET_BUILD: std::time::Duration = std::time::Duration::from_millis(1500);

/// Runs `work`, calling `say` once if it is still running after `quiet`.
/// Work that finishes sooner, a cached binary or a link that fails at once
/// for want of a compiler, says nothing.
fn when_slow<T>(quiet: std::time::Duration, say: impl FnOnce() + Send + 'static, work: impl FnOnce() -> T) -> T {
    let (finished, wait) = std::sync::mpsc::channel::<()>();
    let watcher = std::thread::spawn(move || {
        if wait.recv_timeout(quiet) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
            say();
        }
    });
    let result = work();
    drop(finished);
    let _ = watcher.join();
    result
}

#[cfg(test)]
mod when_slow_tests {
    use super::when_slow;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::Duration;

    fn said_after(work: Duration) -> bool {
        let said = Arc::new(AtomicBool::new(false));
        let flag = said.clone();
        let answer = when_slow(Duration::from_millis(100), move || flag.store(true, Ordering::SeqCst), || {
            std::thread::sleep(work);
            7
        });
        assert_eq!(answer, 7, "the work's own answer comes back");
        said.load(Ordering::SeqCst)
    }

    #[test]
    fn quick_work_says_nothing_and_slow_work_says_so_once() {
        assert!(!said_after(Duration::from_millis(0)), "a cached binary is not mentioned");
        assert!(said_after(Duration::from_millis(400)), "a first build is");
    }
}

/// Run the native tier; if it fails because this machine has no C
/// compiler to link with, or because the corvid-runtime
/// staticlib isn't available on this host, fall back to the
/// interpreter using the same `↻ running via interpreter:` UX prefix
/// the eligibility-scan path emits. Any other failure to link keeps
/// propagating.
///
/// A program the check before the build passed and code generation then
/// cannot compile also runs on the interpreter, with one line that names
/// the refusal and asks for a report (`run_engine`): the program is
/// correct, and the disagreement is the compiler's. Code generation fails
/// before a binary exists, so nothing of the program has run and no effect
/// of it happens twice.
///
/// Used by the `RunTarget::Auto` arm only. `RunTarget::Native`
/// continues to surface the actionable diagnostic from
/// `missing_staticlib_diagnostic` so users who explicitly opted
/// into native still see the recovery instructions instead of a
/// silent fall-back they didn't ask for.
fn try_native_then_interpret(
    path: &Path,
    source: &str,
    ir: &IrFile,
    tools_lib: Option<&Path>,
    args: &[String],
    connector_mode: Option<corvid_ast::ConnectorMode>,
    show_engine: bool,
    switches: &HonouredSwitches,
) -> Result<u8, anyhow::Error> {
    match run_via_native_tier(path, source, ir, tools_lib, args, connector_mode, show_engine, switches) {
        Ok(code) => Ok(code),
        Err(err) if crate::run_engine::late_refusal(&err).is_some() => {
            let refusal = crate::run_engine::late_refusal(&err).expect("matched above");
            eprintln!("{}", crate::run_engine::fell_back_line(&crate::run_engine::late_refusal_words(refusal, ir, source)));
            run_via_interpreter_tier(path, ir, args, connector_mode, switches)
        }
        Err(err) if is_missing_staticlib_error(&err) => {
            eprintln!("↻ running via interpreter: native staticlib unavailable");
            run_via_interpreter_tier(path, ir, args, connector_mode, switches)
        }
        // A machine with no C compiler cannot link a native binary. The
        // program still runs: a newcomer's first `corvid run` must not
        // need a toolchain. `corvid doctor` says how to install one.
        Err(err) if corvid_codegen_cl::host_compiler::is_missing_compiler(&format!("{err:#}")) => {
            // One short line, because it is printed on every run; how
            // to install a compiler is `corvid doctor`'s to say.
            eprintln!("↻ running via interpreter: no C compiler for a native build (`corvid doctor` says how to add one)");
            run_via_interpreter_tier(path, ir, args, connector_mode, switches)
        }
        Err(err) => Err(err),
    }
}

/// Detect the two error shapes that mean "the corvid-runtime
/// staticlib couldn't be found on this host" — the missing-fallback
/// path from `corvid-codegen-cl::link::missing_staticlib_diagnostic`
/// and the `CORVID_RUNTIME_STATICLIB_OVERRIDE points at non-existent
/// path` override-branch error from the same module. Both indicate
/// the runtime staticlib is unavailable for linking on this host;
/// neither indicates a real codegen bug.
///
/// String-matching the diagnostic phrase is acceptable here because
/// the phrases are stable (link.rs has unit tests pinning both) and
/// owned by the same workspace. If the upstream wording ever changes,
/// the link.rs unit test fails first and forces this matcher to
/// follow.
fn is_missing_staticlib_error(err: &anyhow::Error) -> bool {
    let msg = format!("{err:#}");
    msg.contains("corvid-runtime staticlib missing")
        || msg.contains("CORVID_RUNTIME_STATICLIB_OVERRIDE points at non-existent path")
}

/// Interpreter tier: build a `Runtime` with stdin approver + env-driven
/// LLM adapters + JSONL tracer, run the entry agent under the async
/// interpreter, print its return value. Matches prior `run_native`
/// semantics exactly — this is the only path that existed before 12j.
/// Slice 33Q17a: pick the entry agent the same way `run_ir_with_runtime`
/// will (single-agent OR `main` OR ambiguous error), then parse each
/// CLI string against the agent's declared scalar parameter types. We
/// do the parse HERE (not inside the VM call) so the user sees which
/// argument was refused and what to write, in the words native code says
/// too (`corvid_runtime::command_line_arguments`), rather than a generic
/// type mismatch deep in the VM.
fn parse_args_for_entry_agent(
    ir: &IrFile,
    args: &[String],
) -> Result<Vec<Value>, anyhow::Error> {
    if args.is_empty() {
        return Ok(Vec::new());
    }
    // The one rule for the agent a program starts with
    // (`IrFile::entry_agent`), so the arguments are read for the agent
    // that is run.
    let Some(chosen) = ir.entry_agent() else {
        anyhow::bail!("{}", ir.no_entry_agent_sentence(None, corvid_ir::StartedBy::Run).unwrap_or_default());
    };
    // The words native code says too (`corvid_runtime::command_line_arguments`).
    if args.len() != chosen.params.len() {
        let names: Vec<&str> = chosen.params.iter().map(|param| param.name.as_str()).collect();
        anyhow::bail!("{}", corvid_runtime::command_line_arguments::wrong_count(&chosen.name, &names, args.len()));
    }
    // Each argument is read by the request-text rule a path segment, a
    // query field, a form field and a `corvid act` flag use, so every
    // text type (`Decimal`, `Duration`, `Instant`, a plain choice, ...)
    // is accepted here too.
    let types_by_id: std::collections::HashMap<_, _> = ir.types.iter().map(|t| (t.id, t)).collect();
    let mut parsed = Vec::with_capacity(args.len());
    for (param, raw) in chosen.params.iter().zip(args.iter()) {
        let value = match corvid_vm::public_json::decode_request_text(raw, &param.ty, &types_by_id) {
            Some(Ok(value)) => value,
            // Said in the sentence a request's value of that type is told.
            Some(Err(why)) => anyhow::bail!("{}", corvid_runtime::command_line_arguments::refused(&chosen.name, &param.name, raw, &why)),
            None => anyhow::bail!(
                "parameter `{}` of agent `{}` has type `{}`, which a command-line argument cannot carry; \
                 an argument is one of {}",
                param.name,
                chosen.name,
                param.ty.display_name(),
                corvid_types::text_parameters::TEXT_TYPES
            ),
        };
        parsed.push(value);
    }
    Ok(parsed)
}

fn run_via_interpreter_tier(
    path: &Path,
    ir: &IrFile,
    args: &[String],
    connector_mode: Option<corvid_ast::ConnectorMode>,
    switches: &HonouredSwitches,
) -> Result<u8, anyhow::Error> {
    let Some(rt) = interpreter_runtime(path, ir, connector_mode, switches)? else {
        return Ok(1);
    };
    run_entry_with_runtime(path, ir, args, rt)
}

/// What a project's `corvid.toml` and environment say a program at
/// `path` may reach, installed on a runtime: the model catalog, the file
/// root, browser tools, the HTTP allowlist, the embedder and the MCP
/// servers. Every command that runs a program's code installs them here,
/// so `corvid test` and `corvid eval` reach what `corvid run` reaches.
/// They once built a runtime without them, and every file read or write
/// in a test was refused as if no file root were configured.
pub fn apply_project_policies(builder: corvid_runtime::RuntimeBuilder, path: &Path) -> Result<corvid_runtime::RuntimeBuilder, anyhow::Error> {
    let builder = apply_project_config(builder, path)?;
    Ok(corvid_runtime::browser::with_browser_tools(builder))
}

/// What a project's `corvid.toml` and environment say a program at
/// `path` may reach, installed on a runtime: the model catalog, the file
/// root, the HTTP allowlist, the embedder and the MCP servers. Every
/// runtime that runs a program's code reads its project's settings here:
/// [`apply_project_policies`] for the command-line runners, and
/// `corvid serve` directly. Serve once read each setting by hand and
/// left the MCP servers out, so every MCP call a served action made was
/// refused as "not configured" with the entry in `corvid.toml`.
///
/// Browser tools are not part of it: they drive one browser per runtime,
/// which a server's concurrent requests would share.
pub fn apply_project_config(mut builder: corvid_runtime::RuntimeBuilder, path: &Path) -> Result<corvid_runtime::RuntimeBuilder, anyhow::Error> {
    // A `corvid.toml` that does not parse stops every runtime here, naming
    // the file, the line and the reason, before any setting is read: none
    // of them may fall back to its unset behaviour. The loaders below that
    // return a `Result` refuse it as well; `load_io_tool_policy` relies on
    // this check.
    project_config(path).map_err(anyhow::Error::msg)?;
    // The model catalog (`[llm.models.*]`, which overrides declared prices)
    // is the program's project's, wherever the command is started from.
    if let Some(dir) = std::fs::canonicalize(path).ok().and_then(|source| source.parent().map(Path::to_path_buf)) {
        builder = builder.model_catalog_root(dir);
    }

    // Slice 33S1b: install the [io] root policy parsed from
    // corvid.toml (33S0) onto the runtime so the executing
    // io.read_text / io.write_text / io.list_dir tools resolve
    // every caller path through the configured root. CORVID_IO_ROOT
    // env override takes precedence over the corvid.toml value —
    // matches the existing env-override pattern for CORVID_MODEL.
    builder = builder.io_policy(load_io_tool_policy(path));

    // Slice 33S2b: install the [http] allow policy parsed from
    // corvid.toml (33S0) onto the runtime so every connector
    // request goes through the allowlist + always-on SSRF block. CORVID_HTTP_ALLOW env
    // override (comma-separated host list) takes precedence over
    // the corvid.toml value — same env-override pattern as
    // CORVID_IO_ROOT / CORVID_MODEL.
    builder = builder.http_policy(load_http_egress_policy(path).map_err(anyhow::Error::msg)?);
    // The certificate authorities `[http] trust` names, besides the
    // built-in roots; a named file that cannot be used refuses the start.
    builder = builder.http_trust(load_http_trust(path).map_err(anyhow::Error::msg)?);

    // Slice 46g: install the [rag] embedder when configured. Lexical
    // search only when none is declared; a declared embedder that cannot
    // run refuses here, by name.
    if let Some(embedder) = load_rag_embedder(path).map_err(anyhow::Error::msg)? {
        builder = builder.rag_embedder(embedder);
    }

    // Slice 46f: configured MCP servers (untrusted by default —
    // approval-gated through the runtime's approver).
    let mcp_servers = load_mcp_servers(path).map_err(anyhow::Error::msg)?;
    if !mcp_servers.is_empty() {
        builder = builder.mcp_servers(mcp_servers);
    }
    Ok(builder)
}

/// The runtime a program runs on in the interpreter tier from the
/// command line: the stdin approver, the trace, the project's io, http,
/// rag and MCP policy, the connector mode and env-driven models. `None`
/// when the connector startup check refused, with the refusals printed.
/// `corvid run` and `corvid act` both build it here.
///
/// `switches` is what the command decided about the test switches
/// (`corvid_runtime::test_switches::decide`): a stand-in for the model or
/// for tools, and, in a run asked for with `--for-tests`, yes to every
/// approval in place of the terminal.
pub fn interpreter_runtime(
    path: &Path,
    ir: &IrFile,
    connector_mode: Option<corvid_ast::ConnectorMode>,
    switches: &HonouredSwitches,
) -> Result<Option<Runtime>, anyhow::Error> {
    let trace_dir = trace_dir_for(path);
    let recording = Recording::from_environment().map_err(crate::refused::refused)?;
    let tracer = recording.new_run(&trace_dir);

    let approver: std::sync::Arc<dyn corvid_runtime::approvals::Approver> = if switches.approves_all() {
        std::sync::Arc::new(corvid_runtime::approvals::ProgrammaticApprover::always_yes())
    } else {
        std::sync::Arc::new(StdinApprover::new())
    };
    let mut builder = Runtime::builder()
        .approver(approver)
        .tracer(tracer)
        .trace_source(Some(source_for_trace(path, &recording.folder(&trace_dir))));
    #[cfg(feature = "python")]
    if !ir.tools.is_empty() {
        let tools = corvid_runtime::python_tools::install_python_tools(path)?;
        builder = builder.tool_registry(tools);
    }
    builder = apply_project_policies(builder, path)?;

    // Slice 52g-3c: select the connector execution mode (immutable for
    // the process). A program that declares connectors then refuses to
    // start unless a mode was selected — see the closure check below.
    builder = builder.connector_mode(connector_mode);
    // Slice 52g-3c-4: install the real-mode HTTP dispatch specs derived
    // from the IR (unused in mock/replay, but installed uniformly).
    builder = builder.connector_calls(corvid_runtime::connectors::connector_calls_from_ir(ir));
    builder = builder.python_calls(corvid_runtime::python_calls::python_calls_from_ir(ir));

    // B21: recorded answers come before every provider, so they answer
    // every model call and none reaches a provider.
    builder = apply_model_wiring(builder, load_recorded_answers(path).map_err(anyhow::Error::msg)?, switches);
    let rt = builder.build();
    // A `corvid.toml` that could not be read stops the run here, naming it,
    // instead of pricing calls as if it were absent (config location CL-1).
    if let Some(error) = rt.model_catalog_error() {
        anyhow::bail!("{error}");
    }
    // A program that calls Python refuses to start, naming what is
    // missing, instead of stopping at its first call; `corvid serve` and a
    // built program run the same check.
    if let Err(problem) = rt.check_python_at_start() {
        eprintln!("error: {} cannot start: {problem}", path.display());
        return Ok(None);
    }

    // Slice 52g-3c: the connector startup closure. Prove the selected
    // mode is real and executable for every operation, or refuse to
    // start — the connector analogue of Contract Closure (52b). Mock is
    // the executable mode as of this slice; replay/real arrive next and
    // widen `executable_modes`.
    {
        let secret_present = |name: &str| rt.secret_present(name);
        let egress_refusal = |url: &str| rt.egress_refusal(url);
        let ctx = crate::connector_startup::ConnectorRuntimeContext {
            selected_mode: rt.connector_mode(),
            egress_configured: rt.egress_configured(),
            egress_refusal: &egress_refusal,
            replay_source_present: rt.has_replay_source(),
            secret_present: &secret_present,
            executable_modes: &[
                corvid_ast::ConnectorMode::Mock,
                corvid_ast::ConnectorMode::Replay,
                corvid_ast::ConnectorMode::Real,
            ],
        };
        let refusals = crate::connector_startup::check_connector_startup(ir, &ctx);
        if !refusals.is_empty() {
            for refusal in &refusals {
                eprintln!("{}", refusal.message());
            }
            return Ok(None);
        }
    }

    // Slice 52g-3d: deployment evidence. When a program with connectors
    // starts, record the RESOLVED mode as a startup event in the trace,
    // so an audit of a run can see which posture actually executed
    // (the Application Contract records the ALLOWED modes; this records
    // the one selected). The closure above guarantees a mode is present.
    if !ir.connectors.is_empty() {
        if let Some(mode) = rt.connector_mode() {
            let names: Vec<String> = ir.connectors.iter().map(|c| c.name.clone()).collect();
            rt.emit_host_event(
                "connector.mode_selected",
                serde_json::json!({ "mode": mode.as_str(), "connectors": names }),
            );
        }
    }
    Ok(Some(rt))
}

fn run_entry_with_runtime(path: &Path, ir: &IrFile, args: &[String], rt: Runtime) -> Result<u8, anyhow::Error> {
    let tokio_rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let parsed_args = match parse_args_for_entry_agent(ir, args) {
        Ok(v) => v,
        Err(err) => {
            eprintln!("error: {err}");
            return Ok(1);
        }
    };
    // Stream draining must happen INSIDE the same async context as
    // the run: the chunk producer is a task spawned during the run,
    // and it must be driven while stdout drains — a Stream-returning
    // agent streams each chunk to stdout the moment it arrives
    // (printing the stream HANDLE's debug form was the pre-50d
    // behavior).
    let result = tokio_rt.block_on(async {
        match run_ir_with_runtime(ir, None, parsed_args, &rt).await {
            Ok(corvid_vm::Value::Stream(stream)) => {
                use std::io::Write as _;
                loop {
                    match stream.next().await {
                        Some(Ok(chunk)) => {
                            match &chunk {
                                corvid_vm::Value::String(s) => print!("{s}"),
                                other => print!("{other}"),
                            }
                            let _ = std::io::stdout().flush();
                        }
                        Some(Err(err)) => {
                            eprintln!();
                            return Ok(corvid_vm::Value::String(
                                format!("stream error: {err:?}").into(),
                            ));
                        }
                        None => break,
                    }
                }
                println!();
                Ok(corvid_vm::Value::Nothing)
            }
            other => other,
        }
    });

    match result {
        Ok(corvid_vm::Value::Nothing) => Ok(0),
        Ok(value) => {
            // The entry agent `run_ir_with_runtime` ran.
            match ir.entry_agent() {
                Some(agent) => println!("{}", corvid_vm::printed_result(ir, agent, &value)),
                None => println!("{value}"),
            }
            Ok(0)
        }
        Err(RunError::Compile(diags)) => {
            let source = std::fs::read_to_string(path).unwrap_or_default();
            eprint!("{}", render_all_pretty(&diags, path, &source));
            Ok(1)
        }
        Err(RunError::Interp(error)) => {
            eprint!("{}", crate::run_error::render_run_error(&error, path, ir));
            Ok(1)
        }
        Err(other) => {
            eprintln!("error: {other}");
            Ok(1)
        }
    }
}

/// Native tier: produce a binary (via cache when possible) and exec it.
/// The codegen-emitted `main` handles argv decoding and result printing,
/// so we inherit stdin/stdout/stderr and let the binary
/// own the user interaction directly.
fn run_via_native_tier(
    path: &Path,
    source: &str,
    ir: &IrFile,
    tools_lib: Option<&Path>,
    args: &[String],
    connector_mode: Option<corvid_ast::ConnectorMode>,
    show_engine: bool,
    switches: &HonouredSwitches,
) -> Result<u8, anyhow::Error> {
    let start = match std::env::var_os("CORVID_REPLAY_TRACE_PATH") {
        Some(_) => BuiltProgramStart::Replay,
        None => BuiltProgramStart::Live,
    };
    // A native program with connectors is checked as the interpreter's
    // is before it starts, and runs with the selected mode and the
    // project's HTTP policy (native dispatch N1).
    let mut connector_env: Vec<(&str, String)> = Vec::new();
    if !ir.connectors.is_empty() {
        let policy = load_http_egress_policy(path).map_err(anyhow::Error::msg)?;
        let secret_present = |name: &str| std::env::var_os(name).is_some_and(|v| !v.is_empty());
        let egress_refusal = |url: &str| {
            policy.check(url).err().map(|err| match err {
                corvid_runtime::RuntimeError::ToolFailed { message, .. } => message,
                other => other.to_string(),
            })
        };
        let ctx = crate::connector_startup::ConnectorRuntimeContext {
            selected_mode: connector_mode,
            egress_configured: policy.is_configured(),
            egress_refusal: &egress_refusal,
            replay_source_present: start == BuiltProgramStart::Replay,
            secret_present: &secret_present,
            executable_modes: &[corvid_ast::ConnectorMode::Replay, corvid_ast::ConnectorMode::Real],
        };
        let refusals = crate::connector_startup::check_connector_startup(ir, &ctx);
        if !refusals.is_empty() {
            for refusal in &refusals {
                eprintln!("{}", refusal.message());
            }
            return Ok(1);
        }
        if let Some(mode) = connector_mode {
            connector_env.push(("CORVID_CONNECTOR_MODE", mode.as_str().to_string()));
        }
        if policy.is_configured() {
            connector_env.push(("CORVID_HTTP_ALLOW", policy.allow_list().join(",")));
        }
    }
    let binary = when_slow(QUIET_BUILD, || eprintln!("{FIRST_BUILD_NOTE}"), || cached_native(path, source, ir, tools_lib, switches.any()))?.path;
    // Before every run, cached or not: the binary's models are placed
    // beside it again and the project's variables are added.
    connector_env.extend(prepare_built_program(path, ir, &binary, start)?);
    // `corvid run` is a development command, so it records the run under
    // the project's `target/trace`, as it does on the interpreter. A
    // compiled binary run on its own follows the program's `traces:`
    // instead (lineage L5). What the environment asks for wins, on the
    // interpreter and here alike, and the binary reads it itself: recording
    // off, or the one file it names.
    let trace_dir = trace_dir_for(path);
    let recording = Recording::from_environment().map_err(crate::refused::refused)?;
    if recording == Recording::AsUsual {
        std::fs::create_dir_all(&trace_dir).map_err(|e| anyhow::anyhow!("create `{}`: {e}", trace_dir.display()))?;
        // One id names the file and the run, as on the interpreter.
        let run_id = corvid_runtime::fresh_run_id();
        let trace_path = trace_dir.join(format!("{run_id}.jsonl"));
        connector_env.push((corvid_runtime::trace_switch::PATH_ENV, trace_path.display().to_string()));
        connector_env.push((corvid_runtime::TRACE_RUN_ID_ENV, run_id));
    }
    if !recording.is_off() {
        // The trace names the program it is a run of, as an interpreter
        // run's does, so `corvid replay <trace>` finds it.
        connector_env.push((corvid_runtime::TRACE_SOURCE_ENV, source_for_trace(path, &recording.folder(&trace_dir))));
    }
    // Said once the binary exists and before it starts, so a run that
    // falls back to the interpreter never says it ran as native code.
    if show_engine {
        eprintln!("{}", crate::run_engine::RAN_AS_NATIVE_CODE);
    }
    // Slice 33Q17a: forward CLI positional args verbatim. The
    // codegen-emitted `main` decodes argv per parameter type, so the
    // shape is the same as a normal C-style `prog arg1 arg2 ...` —
    // pass the strings through.
    let status = std::process::Command::new(&binary)
        .args(args)
        .envs(connector_env)
        .status()
        .map_err(|e| anyhow::anyhow!("spawn native binary `{}`: {e}", binary.display()))?;
    // A program the operating system stopped had no chance to say why, so
    // it is said for it: a run never fails without a word.
    if let Some(stopped) = corvid_runtime::process_end::stopped(&status) {
        eprintln!("error: {stopped}");
    }
    Ok(status.code().unwrap_or(1) as u8)
}

/// Result of asking the cache for a compiled binary — used by tests to
/// verify cache hits without re-timing the whole pipeline.
#[derive(Debug, Clone)]
pub struct CachedNativeBinary {
    pub path: PathBuf,
    /// `true` if the binary already existed in the cache (no recompile
    /// happened this call); `false` if we compiled it now.
    pub from_cache: bool,
}

/// Core compile-or-reuse path. Hashes the inputs to pick a cache slot,
/// uses the existing binary if it's there, otherwise invokes codegen
/// + link and stores the result keyed by that hash.
///
/// Does NOT run the binary — that's the caller's job. Exposed as `pub`
/// so tests + future `corvid build --cache` tooling can observe the
/// cache state without executing.
pub fn build_or_get_cached_native(
    path: &Path,
    source: &str,
    ir: &IrFile,
    tools_lib: Option<&Path>,
) -> anyhow::Result<CachedNativeBinary> {
    cached_native(path, source, ir, tools_lib, false)
}

/// [`build_or_get_cached_native`], built for tests: for a tool or a test
/// that starts the binary with a test switch set, such as the shadow
/// daemon, which approves its own replays, or a test with the mock model.
/// The binary does not say which switches are on; its caller knows. A
/// plain binary refuses to start with one set.
pub fn build_or_get_cached_native_for_tests(
    path: &Path,
    source: &str,
    ir: &IrFile,
    tools_lib: Option<&Path>,
) -> anyhow::Result<CachedNativeBinary> {
    cached_native(path, source, ir, tools_lib, true)
}

/// [`build_or_get_cached_native`] for `corvid run`, which builds its
/// binary for tests only when the run honours a test switch
/// (`for_tests`). A binary built for tests carries the mark, so its cache
/// key says so: a plain run never starts a test build from the cache, nor
/// a test run a plain one.
fn cached_native(
    path: &Path,
    source: &str,
    ir: &IrFile,
    tools_lib: Option<&Path>,
    for_tests: bool,
) -> anyhow::Result<CachedNativeBinary> {
    let cache_dir = native_cache::cache_dir_for(path);
    // Both the path and contents of a tools library distinguish cached executables.
    let tools_lib_str = tools_lib
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    let base = native_cache::cache_key_with_tools(source, &tools_lib_str);
    let key = match ir.import_fingerprint {
        Some(digest) => format!("{base}-{}", corvid_hex::encode(&digest)),
        None => base,
    };
    // A binary embeds each of its Python files' checksums and refuses a
    // changed one, so a changed file is a new binary, never a cached one
    // that would refuse to start.
    let key = match crate::build::python_calls_fingerprint(path, ir) {
        Some(digest) => format!("{key}-{digest}"),
        None => key,
    };
    let key = if for_tests { format!("{key}-for-tests") } else { key };
    let cached = native_cache::cached_binary_path(&cache_dir, &key);
    if cached.exists() {
        return Ok(CachedNativeBinary {
            path: cached,
            from_cache: true,
        });
    }
    std::fs::create_dir_all(&cache_dir)
        .map_err(|e| anyhow::anyhow!("create cache dir `{}`: {e}", cache_dir.display()))?;
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("program")
        .to_string();
    let module_name = format!("corvid_native_{key}");
    // A concurrent runner must see either a complete executable or a miss.
    let staging = tempfile::Builder::new().prefix(".build-").tempdir_in(&cache_dir)?;
    let target_bin = staging.path().join(&key);
    // Forward the tools lib (if any) to the linker so
    // `__corvid_tool_<name>` symbols resolve against the user's
    // compiled `#[tool]` implementations.
    let extra_libs_owned: Vec<&Path> = tools_lib.iter().copied().collect();
    let produced = corvid_codegen_cl::build_native_to_disk_with(
        ir,
        &module_name,
        &target_bin,
        &extra_libs_owned,
        // `corvid run` said the line itself before it chose a tier.
        // It is built and run at once, from its project, so it is not held to
        // a file beside it (`CarriedSettings::Unchecked`).
        corvid_codegen_cl::BuiltFor { tests: for_tests, started_by_one_that_says_the_line: true, ..Default::default() },
    )
    // The error is kept under the words, so a caller can tell a program
    // code generation refuses from a link that failed (`run_engine`).
    .map_err(|e| anyhow::Error::new(e).context(format!("native codegen failed for `{stem}`")))?;
    let from_cache = match std::fs::rename(&produced, &cached) {
        Ok(()) => false,
        Err(_) if cached.is_file() => true,
        Err(error) => return Err(error.into()),
    };
    Ok(CachedNativeBinary { path: cached, from_cache })
}

pub use corvid_runtime::trace_directory::source_for_trace;

/// Pick a trace directory next to the source file's project root.
pub fn trace_dir_for(source_path: &Path) -> PathBuf {
    let mut ancestor: Option<&Path> = source_path.parent();
    while let Some(dir) = ancestor {
        if dir.file_name().map(|n| n == "src").unwrap_or(false) {
            if let Some(project_root) = dir.parent() {
                return project_root.join("target").join("trace");
            }
        }
        ancestor = dir.parent();
    }
    let parent = source_path.parent().unwrap_or_else(|| Path::new("."));
    parent.join("target").join("trace")
}

#[cfg(test)]
mod tests {
    use super::is_missing_staticlib_error;

    /// Slice 52g-3d: a program that declares a connector records the
    /// RESOLVED mode as a startup event, so an audit of a run can see
    /// which posture actually executed.
    #[test]
    fn a_connector_program_records_the_selected_mode_at_startup() {
        use super::{run_with_target, trace_dir_for, RunTarget};
        use corvid_ast::ConnectorMode;
        use corvid_trace_schema::{read_events_from_path, TraceEvent};

        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("main.cor");
        std::fs::write(
            &path,
            r#"
effect http_read:
    cost: 1.0

type Repo:
    name: String

connector github:
    timeout: 10s
    redirects: never
    published: no
    base_url: "https://api.github.com"
    auth: bearer(secret("GITHUB_TOKEN"))
    modes: [mock, real]
    operation get_repo(owner: String, repo: String) -> Repo uses http_read:
        GET "/repos/{owner}/{repo}"
        mock: Repo("corvid")

agent main() -> String:
    r = get_repo("micrurus", "corvid")
    return r.name
"#,
        )
        .unwrap();

        let code = run_with_target(
            &path,
            RunTarget::Interpreter,
            None,
            &[],
            Some(ConnectorMode::Mock),
        )
        .expect("run");
        assert_eq!(code, 0);

        let trace_dir = trace_dir_for(&path);
        let jsonl = std::fs::read_dir(&trace_dir)
            .expect("trace dir exists")
            .filter_map(|e| e.ok().map(|e| e.path()))
            .find(|p| p.extension().map(|x| x == "jsonl").unwrap_or(false))
            .expect("a trace .jsonl was written");
        let events = read_events_from_path(&jsonl).expect("trace deserializes");
        let recorded = events.iter().any(|e| {
            matches!(e, TraceEvent::HostEvent { name, payload, .. }
                if name == "connector.mode_selected"
                    && payload.get("mode").and_then(|m| m.as_str()) == Some("mock"))
        });
        assert!(
            recorded,
            "the trace must record connector.mode_selected=mock as deployment evidence"
        );
    }

    #[test]
    fn detects_missing_staticlib_diagnostic_phrase() {
        // 20m-B regression: the auto-fallback branch must recognise
        // the canonical missing-fallback message produced by
        // `corvid_codegen_cl::link::missing_staticlib_diagnostic`,
        // wrapped by anyhow context as it bubbles up from
        // `run_via_native_tier`.
        let err = anyhow::anyhow!(
            "build native binary: link failed: corvid-runtime staticlib missing at `/dev/null/corvid_native_runtime.lib`. To fix this, ..."
        );
        assert!(
            is_missing_staticlib_error(&err),
            "should match canonical missing-fallback phrase"
        );
    }

    #[test]
    fn detects_override_branch_phrase() {
        // The `CORVID_RUNTIME_STATICLIB_OVERRIDE` override branch in
        // `link.rs` returns a different error string when the override
        // path doesn't exist. Same audience hits both paths
        // (staticlib unavailable on this host), so the auto-fallback
        // matcher must catch both.
        let err = anyhow::anyhow!(
            "CORVID_RUNTIME_STATICLIB_OVERRIDE points at non-existent path `/tmp/missing.lib`"
        );
        assert!(
            is_missing_staticlib_error(&err),
            "should match override-branch phrase"
        );
    }

    #[test]
    fn rejects_unrelated_codegen_errors() {
        // Real codegen / link bugs (anything not staticlib-discovery)
        // must NOT trigger silent fall-back — those are bugs the user
        // should see.
        let err = anyhow::anyhow!("link failed: undefined symbol __corvid_unknown_helper");
        assert!(
            !is_missing_staticlib_error(&err),
            "non-staticlib link errors must propagate"
        );
        let err = anyhow::anyhow!("codegen failed: cranelift rejected basic block");
        assert!(
            !is_missing_staticlib_error(&err),
            "codegen errors must propagate"
        );
    }
}

/// Slice 33S1b — build the `IoToolPolicy` for a `corvid run` /
/// `corvid serve` invocation. Resolution order:
///
///   1. `CORVID_IO_ROOT` env var (overrides config; matches the
///      existing env-override pattern for CORVID_MODEL etc.).
///   2. `[io] root` from the loaded `corvid.toml`. Relative paths
///      anchor against the corvid.toml directory; absolute paths
///      are taken as-is.
///   3. None (unconfigured). Every executing file-I/O call then
///      fails closed with the missing-config diagnostic — the
///      33S0 security model.
///
/// Public so the embed paths (`corvid serve`, custom embedders)
/// can share this loading logic instead of re-implementing the
/// precedence.
/// Slice 46g: build the embedding provider from `[rag]` in
/// corvid.toml. `embedder = "openai"` needs OPENAI_API_KEY in the
/// environment; `embedder = "ollama"` takes an optional
/// `endpoint`. No `[rag]` table (or a missing key) means NO
/// embedder — retrieval degrades honestly to lexical search.
/// B21: the recorded answers a run's model calls are served from, or
/// `None` when the configured model answers. `CORVID_ANSWERS` (`recorded`
/// or `live`, set by `corvid run --live`) overrides `corvid.toml`'s
/// `[models] answers` for one run, as `CORVID_MODEL` overrides the model.
/// The answers live in `answers/` beside `corvid.toml`, or beside the
/// source file when the project has none.
pub fn load_recorded_answers(
    source_path: &Path,
) -> Result<Option<std::sync::Arc<corvid_runtime::llm::recorded::RecordedAnswers>>, String> {
    let declared = project_config(source_path)?.map(|(_, config)| config.models).unwrap_or_default();
    corvid_runtime::llm::answer_source::recorded_answers_for(declared, answers_dir_for(source_path)?)
}

/// What a built program is started to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuiltProgramStart {
    /// Run, calling whatever the program calls.
    Live,
    /// Replay a recording (`CORVID_REPLAY_TRACE_PATH`).
    Replay,
}

/// Why a built program could not be made ready to start.
#[derive(Debug)]
pub enum PrepareBuiltProgramError {
    /// A model the program imports could not be placed beside the binary,
    /// or changed after the program was checked.
    Models(String),
    /// The project's `answers` line cannot be read; the message names it.
    Answers(String),
    /// The program's Python files or the Python plugin could not be placed
    /// beside the binary; the message names which.
    Python(String),
}

impl std::fmt::Display for PrepareBuiltProgramError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Models(message) | Self::Answers(message) | Self::Python(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for PrepareBuiltProgramError {}

/// Make the built program at `binary`, for the project at `source_path`,
/// ready to start as the interpreter would run it, and return the
/// variables to start it with. `corvid run` and the shadow daemon's native
/// tier both call this before every start, so the two cannot drift.
///
/// - Each model the program imports is placed beside the binary (NL-2b).
///   The build cache is shared, so this is done again before every start,
///   cached binary or not. So are its Python files and the Python plugin,
///   for a program that starts to run. A replay answers each Python call
///   from the recording and its start check skips Python, so it needs
///   neither, and goes on where they are gone.
/// - The project's recorded answers, when it chose them (first run offline
///   F3b), and the model on this computer it names for what nobody
///   recorded.
/// - The project's `corvid.toml`, the one the interpreter reads for this
///   source: a built binary otherwise reads the file beside itself, and a
///   cached one sits in the build cache, so it would run without the
///   project's MCP servers, model catalog and the rest. A file the person
///   named with `CORVID_CONFIG` is theirs and is passed on as it is.
///
/// A model that cannot be placed, or a project whose `answers` line cannot
/// be read, is refused by name.
pub fn prepare_built_program(
    source_path: &Path,
    ir: &IrFile,
    binary: &Path,
    start: BuiltProgramStart,
) -> Result<Vec<(&'static str, String)>, PrepareBuiltProgramError> {
    crate::build::place_models_beside(source_path, ir, binary)
        .map_err(|error| PrepareBuiltProgramError::Models(error.to_string()))?;
    // Its Python, by the function `corvid build` places it with: the
    // project's files beside the binary and the plugin in its `../lib/`.
    if start == BuiltProgramStart::Live {
        crate::build::place_python_beside(source_path, ir, binary).map_err(|error| PrepareBuiltProgramError::Python(error.to_string()))?;
    }
    project_env_for_built_program(source_path).map_err(PrepareBuiltProgramError::Answers)
}

/// The variables of `prepare_built_program`: recorded answers and the
/// project's `corvid.toml`.
fn project_env_for_built_program(source_path: &Path) -> Result<Vec<(&'static str, String)>, String> {
    let mut env = Vec::new();
    if let Some(answers) = load_recorded_answers(source_path)? {
        env.push((corvid_runtime::llm::providers::RECORDED_ANSWERS_DIR_ENV, answers_dir_for(source_path)?.display().to_string()));
        if let Some(model) = answers.unrecorded_model() {
            env.push((corvid_runtime::llm::providers::UNRECORDED_MODEL_ENV, model.to_string()));
        }
    }
    if std::env::var_os("CORVID_CONFIG").is_none_or(|named| named.is_empty()) {
        if let Some((config, _)) = project_config(source_path)? {
            env.push(("CORVID_CONFIG", config.display().to_string()));
        }
    }
    Ok(env)
}

/// B21: where a project's recorded answers live: `answers/` beside
/// `corvid.toml`, or beside the source file when the project has none.
/// Reading (`load_recorded_answers`) and recording (`corvid run
/// --record`) both use this. A `corvid.toml` that cannot be read is
/// refused, naming it, rather than reading answers from beside the source.
pub fn answers_dir_for(source_path: &Path) -> Result<std::path::PathBuf, String> {
    Ok(project_config(source_path)?
        .and_then(|(toml, _)| toml.parent().map(Path::to_path_buf))
        .or_else(|| source_path.parent().map(Path::to_path_buf))
        .unwrap_or_default()
        .join("answers"))
}

/// The project's `corvid.toml` for `source_path`, or the refusal naming
/// the file, line and reason when it cannot be read. Every setting this
/// file's loaders read goes through it, so a file that does not parse is
/// never taken for no file.
fn project_config(source_path: &Path) -> Result<Option<(PathBuf, corvid_types::CorvidConfig)>, String> {
    crate::config_loader::project_config_for(source_path).map_err(|unreadable| unreadable.to_string())
}

/// The `[rag]` embedder `corvid.toml` declares. `Ok(None)` when it
/// declares none, which is the one case retrieval uses term-scored
/// lexical search. A declared embedder that cannot run (its key is not
/// set, or its name is not a provider) is refused by name rather than
/// silently searching lexically, so a program never quietly gets weaker
/// results than its configuration asks for.
pub fn load_rag_embedder(
    source_path: &Path,
) -> Result<Option<std::sync::Arc<dyn corvid_runtime::rag::RagEmbedder>>, String> {
    let Some((_, config)) = project_config(source_path)? else { return Ok(None) };
    let Some(provider) = config.rag.embedder.as_deref() else { return Ok(None) };
    let model = config.rag.model.clone().unwrap_or_default();
    Ok(match provider {
        "openai" => {
            let key = std::env::var("OPENAI_API_KEY").ok().filter(|key| !key.trim().is_empty()).ok_or_else(|| {
                "`[rag] embedder = \"openai\"` needs `OPENAI_API_KEY`, which is not set. Set it, or remove \
                 the `embedder` line to search lexically"
                    .to_string()
            })?;
            let model = if model.is_empty() {
                "text-embedding-3-small".to_string()
            } else {
                model
            };
            Some(std::sync::Arc::new(
                corvid_runtime::rag::OpenAiEmbedder::new(key, model),
            ))
        }
        "ollama" => {
            let model = if model.is_empty() {
                "nomic-embed-text".to_string()
            } else {
                model
            };
            let mut embedder = corvid_runtime::rag::OllamaEmbedder::new(model);
            if let Some(endpoint) = config.rag.endpoint.as_deref() {
                embedder = embedder.with_endpoint(endpoint);
            }
            Some(std::sync::Arc::new(embedder))
        }
        other => {
            return Err(format!(
                "`[rag] embedder = \"{other}\"` is not an embedder Corvid runs; valid: `\"openai\"`, `\"ollama\"`. \
                 Remove the `embedder` line to search lexically"
            ))
        }
    })
}

/// Slice 46f: build the MCP server map from `[mcp.servers]` in
/// corvid.toml. Servers default to UNTRUSTED (approval-gated). No
/// `corvid.toml` means no servers; one that cannot be read is refused.
pub fn load_mcp_servers(
    source_path: &Path,
) -> Result<std::collections::HashMap<String, corvid_runtime::mcp::McpServerConfig>, String> {
    let Some((_, config)) = project_config(source_path)? else {
        return Ok(Default::default());
    };
    Ok(corvid_runtime::mcp::servers_from_config(&config.mcp))
}

pub fn load_io_tool_policy(source_path: &Path) -> IoToolPolicy {
    // The rule is the runtime's, so a built program follows it too.
    let config = load_corvid_config_with_path_for(source_path);
    IoToolPolicy::from_environment_or_config(config.as_ref().map(|(file, config)| (file.as_path(), config.io.root.as_deref())))
}

/// Slice 33S2b — build the `HttpEgressPolicy` for a `corvid run` /
/// `corvid serve` invocation. Resolution order mirrors
/// `load_io_tool_policy` exactly:
///
///   1. `CORVID_HTTP_ALLOW` env var (overrides config; matches the
///      existing env-override pattern for CORVID_MODEL /
///      CORVID_IO_ROOT). Value is a comma-separated host list:
///      `CORVID_HTTP_ALLOW=api.example.com,api.anthropic.com`.
///      Empty entries are stripped; whitespace around hosts is
///      trimmed.
///   2. `[http] allow = [...]` from the loaded `corvid.toml`. Each
///      entry is taken verbatim (lowercase comparison happens
///      inside `HttpEgressPolicy::check`).
///   3. None (unconfigured). Every executing HTTP call then fails
///      closed with the missing-config diagnostic — the 33S0
///      security model.
///
/// The SSRF block is a structural property of
/// `HttpEgressPolicy::check`; it runs regardless of which path
/// supplied the allowlist, and there is no env override that can
/// disable it.
///
/// Public so the embed paths (`corvid serve`, custom embedders)
/// can share this loading logic instead of re-implementing the
/// precedence.
pub fn load_http_egress_policy(source_path: &Path) -> Result<HttpEgressPolicy, String> {
    http_egress_policy_from(std::env::var("CORVID_HTTP_ALLOW").ok().as_deref(), source_path)
}

/// The certificate authorities the project's `[http] trust` names, read
/// from the directory holding its `corvid.toml`. No project file, or no
/// `trust` line, means the built-in roots only. There is no environment
/// override: whom a program trusts is said in its configuration, which
/// `CORVID_CONFIG` can name for a built program.
pub fn load_http_trust(source_path: &Path) -> Result<corvid_runtime::http_trust::HttpTrust, String> {
    let Some((toml_path, config)) = project_config(source_path)? else {
        return Ok(corvid_runtime::http_trust::HttpTrust::built_in_only());
    };
    let base = toml_path.parent().unwrap_or_else(|| Path::new("."));
    corvid_runtime::http_trust::HttpTrust::load(&config.http.trust, base)
}

/// [`load_http_egress_policy`] with the `CORVID_HTTP_ALLOW` value given,
/// so the precedence can be tested without changing the process
/// environment, which other tests in the same process read.
fn http_egress_policy_from(env_allow: Option<&str>, source_path: &Path) -> Result<HttpEgressPolicy, String> {
    // A `corvid.toml` that cannot be read is refused even when the
    // environment names the hosts: the file says more than the allowlist.
    let project = project_config(source_path)?;

    // 1. Env override.
    if let Some(policy) = env_allow.and_then(HttpEgressPolicy::from_allow_list) {
        return Ok(policy);
    }

    // 2. corvid.toml.
    if let Some((_toml_path, config)) = project {
        // An empty allow list is intentional: it signals "the
        // project has been configured, but no hosts are
        // approved yet" — fail-closed. The configured-vs-
        // unset distinction is preserved here by passing the
        // (possibly empty) list through `HttpEgressPolicy::new`.
        return Ok(HttpEgressPolicy::new(Some(&config.http.allow)));
    }

    // 3. Unconfigured — fail-closed default.
    Ok(HttpEgressPolicy::unset())
}

#[cfg(test)]
mod io_policy_loader_tests {
    use super::*;

    /// `CORVID_IO_ROOT` is one variable for the whole test process, and
    /// these tests set and clear it; each holds this lock while it does, so
    /// one never reads another's value. Without it, one test's override was
    /// seen by another as the configured root, failing CI now and then.
    static IO_ROOT_ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn io_root_env() -> std::sync::MutexGuard<'static, ()> {
        IO_ROOT_ENV.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Slice 33S1b — corvid.toml with `[io] root = "."` produces
    /// a configured policy with the corvid.toml's parent dir as
    /// the resolved root.
    #[test]
    fn corvid_toml_with_relative_root_dot_anchors_against_toml_dir() {
        let _env = io_root_env();
        let tmp = tempfile::tempdir().expect("tmp");
        let project = tmp.path();
        std::fs::write(
            project.join("corvid.toml"),
            "[io]\nroot = \".\"\n",
        )
        .expect("write corvid.toml");
        let source = project.join("src").join("main.cor");
        std::fs::create_dir_all(source.parent().unwrap()).unwrap();
        std::fs::write(&source, "agent main() -> Int:\n    return 0\n").unwrap();

        let prior_env = std::env::var("CORVID_IO_ROOT").ok();
        // SAFETY: the tests that change this variable hold `io_root_env()`.
        unsafe { std::env::remove_var("CORVID_IO_ROOT") };

        let policy = load_io_tool_policy(&source);

        if let Some(v) = prior_env {
            unsafe { std::env::set_var("CORVID_IO_ROOT", v) };
        }

        assert!(
            policy.is_configured(),
            "configured corvid.toml should produce a configured policy"
        );
        let root = policy.root_path().expect("configured policy has root");
        // Project dir may be a symlinked /tmp path on some hosts —
        // normalize both sides via the policy's own resolver,
        // which uses the same normalize_path helper.
        assert!(
            root.ends_with(project.file_name().unwrap()),
            "configured root should be the corvid.toml dir; got {root:?}, expected to end with {project:?}"
        );
    }

    /// Slice 33S1b — missing `[io] root` (corvid.toml exists but
    /// no `[io]` table) produces an unconfigured policy. Every
    /// executing file-I/O call then fails closed.
    #[test]
    fn corvid_toml_without_io_section_produces_unconfigured_policy() {
        let _env = io_root_env();
        let tmp = tempfile::tempdir().expect("tmp");
        let project = tmp.path();
        std::fs::write(
            project.join("corvid.toml"),
            "[run]\ntarget = \"interpreter\"\n",
        )
        .expect("write corvid.toml");
        let source = project.join("src").join("main.cor");
        std::fs::create_dir_all(source.parent().unwrap()).unwrap();
        std::fs::write(&source, "agent main() -> Int:\n    return 0\n").unwrap();

        let prior_env = std::env::var("CORVID_IO_ROOT").ok();
        unsafe { std::env::remove_var("CORVID_IO_ROOT") };

        let policy = load_io_tool_policy(&source);

        if let Some(v) = prior_env {
            unsafe { std::env::set_var("CORVID_IO_ROOT", v) };
        }

        assert!(
            !policy.is_configured(),
            "no [io] section should produce an unconfigured policy"
        );
    }

    /// Slice 33S1b — `CORVID_IO_ROOT` env var takes precedence
    /// over `[io] root` in corvid.toml. Matches the existing
    /// env-override pattern for CORVID_MODEL.
    #[test]
    fn env_var_overrides_corvid_toml_io_root() {
        let _env = io_root_env();
        let tmp = tempfile::tempdir().expect("tmp");
        let project = tmp.path();
        let env_root = tmp.path().join("override_root");
        std::fs::create_dir_all(&env_root).unwrap();
        std::fs::write(
            project.join("corvid.toml"),
            "[io]\nroot = \"./from_toml\"\n",
        )
        .expect("write corvid.toml");
        let source = project.join("src").join("main.cor");
        std::fs::create_dir_all(source.parent().unwrap()).unwrap();
        std::fs::write(&source, "agent main() -> Int:\n    return 0\n").unwrap();

        let prior_env = std::env::var("CORVID_IO_ROOT").ok();
        unsafe { std::env::set_var("CORVID_IO_ROOT", env_root.to_str().unwrap()) };

        let policy = load_io_tool_policy(&source);

        match prior_env {
            Some(v) => unsafe { std::env::set_var("CORVID_IO_ROOT", v) },
            None => unsafe { std::env::remove_var("CORVID_IO_ROOT") },
        }

        assert!(policy.is_configured());
        let root = policy.root_path().expect("configured");
        assert!(
            root.ends_with("override_root"),
            "CORVID_IO_ROOT env override should win over corvid.toml; got {root:?}"
        );
    }
}

#[cfg(test)]
mod http_policy_loader_tests {
    //! Slice 33S2b — loader unit tests mirroring the
    //! `io_policy_loader_tests` mod. Resolution precedence:
    //! `CORVID_HTTP_ALLOW` env override > `[http] allow` from
    //! corvid.toml > unconfigured (fail-closed default).
    //!
    //! The tests give the `CORVID_HTTP_ALLOW` value to
    //! `http_egress_policy_from` directly rather than setting the
    //! process-wide variable, which other tests running in parallel
    //! read.

    use super::*;

    /// 33S2b — corvid.toml with `[http] allow = ["api.example.com"]`
    /// produces a configured policy whose `allow_list` includes
    /// the host.
    #[test]
    fn corvid_toml_with_http_allow_produces_configured_policy() {
        let tmp = tempfile::tempdir().expect("tmp");
        let project = tmp.path();
        std::fs::write(
            project.join("corvid.toml"),
            "[http]\nallow = [\"api.example.com\", \"api.anthropic.com\"]\n",
        )
        .expect("write corvid.toml");
        let source = project.join("src").join("main.cor");
        std::fs::create_dir_all(source.parent().unwrap()).unwrap();
        std::fs::write(&source, "agent main() -> Int:\n    return 0\n").unwrap();

        let policy = http_egress_policy_from(None, &source).expect("the project's corvid.toml parses");

        assert!(
            policy.is_configured(),
            "non-empty [http] allow should produce a configured policy"
        );
        let allow = policy.allow_list();
        assert!(
            allow.contains(&"api.example.com".to_string()),
            "configured allowlist should contain api.example.com; got {allow:?}"
        );
        assert!(
            allow.contains(&"api.anthropic.com".to_string()),
            "configured allowlist should contain api.anthropic.com; got {allow:?}"
        );
    }

    /// 33S2b — corvid.toml with an empty `[http] allow = []`
    /// produces an unconfigured policy. Same fail-closed shape
    /// as missing-section: the empty-list-and-missing-section
    /// distinction is intentional UX (the scaffolded
    /// corvid.toml uses an empty allow list to make the
    /// security boundary visible without granting any default
    /// host access).
    #[test]
    fn corvid_toml_with_empty_http_allow_produces_unconfigured_policy() {
        let tmp = tempfile::tempdir().expect("tmp");
        let project = tmp.path();
        std::fs::write(
            project.join("corvid.toml"),
            "[http]\nallow = []\n",
        )
        .expect("write corvid.toml");
        let source = project.join("src").join("main.cor");
        std::fs::create_dir_all(source.parent().unwrap()).unwrap();
        std::fs::write(&source, "agent main() -> Int:\n    return 0\n").unwrap();

        let policy = http_egress_policy_from(None, &source).expect("the project's corvid.toml parses");

        assert!(
            !policy.is_configured(),
            "empty [http] allow should fail closed like missing section"
        );
    }

    /// 33S2b — corvid.toml WITHOUT a `[http]` section produces
    /// an unconfigured policy. Every executing HTTP call then
    /// fails closed.
    #[test]
    fn corvid_toml_without_http_section_produces_unconfigured_policy() {
        let tmp = tempfile::tempdir().expect("tmp");
        let project = tmp.path();
        std::fs::write(
            project.join("corvid.toml"),
            "[run]\ntarget = \"interpreter\"\n",
        )
        .expect("write corvid.toml");
        let source = project.join("src").join("main.cor");
        std::fs::create_dir_all(source.parent().unwrap()).unwrap();
        std::fs::write(&source, "agent main() -> Int:\n    return 0\n").unwrap();

        let policy = http_egress_policy_from(None, &source).expect("the project's corvid.toml parses");

        assert!(
            !policy.is_configured(),
            "no [http] section should produce an unconfigured policy"
        );
    }

    /// 33S2b — `CORVID_HTTP_ALLOW` env var takes precedence
    /// over `[http] allow` in corvid.toml. Mirrors the existing
    /// `CORVID_IO_ROOT` env-override pattern from 33S1b.
    /// Comma-separated entries are parsed; whitespace trimmed.
    #[test]
    fn env_var_overrides_corvid_toml_http_allow() {
        let tmp = tempfile::tempdir().expect("tmp");
        let project = tmp.path();
        std::fs::write(
            project.join("corvid.toml"),
            "[http]\nallow = [\"from-toml.example\"]\n",
        )
        .expect("write corvid.toml");
        let source = project.join("src").join("main.cor");
        std::fs::create_dir_all(source.parent().unwrap()).unwrap();
        std::fs::write(&source, "agent main() -> Int:\n    return 0\n").unwrap();

        let policy = http_egress_policy_from(Some("env-host-one.example, env-host-two.example"), &source).expect("the project's corvid.toml parses");

        assert!(policy.is_configured());
        let allow = policy.allow_list();
        assert!(
            allow.contains(&"env-host-one.example".to_string()),
            "env override should populate first host; got {allow:?}"
        );
        assert!(
            allow.contains(&"env-host-two.example".to_string()),
            "env override should populate second host; got {allow:?}"
        );
        assert!(
            !allow.iter().any(|h| h.contains("from-toml")),
            "env override should fully replace corvid.toml allowlist; got {allow:?}"
        );
    }

    /// 33S2b — `CORVID_HTTP_ALLOW` set to whitespace or comma-
    /// only garbage falls back to the corvid.toml value (or
    /// unconfigured if no toml). The env override should
    /// require at least one non-empty host to take effect.
    #[test]
    fn env_var_with_only_whitespace_falls_back_to_corvid_toml() {
        let tmp = tempfile::tempdir().expect("tmp");
        let project = tmp.path();
        std::fs::write(
            project.join("corvid.toml"),
            "[http]\nallow = [\"fallback.example\"]\n",
        )
        .expect("write corvid.toml");
        let source = project.join("src").join("main.cor");
        std::fs::create_dir_all(source.parent().unwrap()).unwrap();
        std::fs::write(&source, "agent main() -> Int:\n    return 0\n").unwrap();

        let policy = http_egress_policy_from(Some("   ,, ,  "), &source).expect("the project's corvid.toml parses");

        assert!(
            policy.is_configured(),
            "whitespace-only env override should fall back to corvid.toml"
        );
        let allow = policy.allow_list();
        assert!(
            allow.contains(&"fallback.example".to_string()),
            "corvid.toml fallback should win when env is garbage; got {allow:?}"
        );
    }

    /// A `corvid.toml` that does not parse is refused by every loader of
    /// the project's settings, naming the file and the line, never read
    /// as no file (whose policies are the unset ones). The environment's
    /// allowlist does not paper over it: the file says more than hosts.
    #[test]
    fn a_corvid_toml_that_does_not_parse_is_refused_by_every_settings_loader() {
        let tmp = tempfile::tempdir().expect("tmp");
        let project = tmp.path();
        std::fs::write(project.join("corvid.toml"), "[http]\nallow = [\"api.example.com\"\n\n[mcp.servers.files]\ncommand = \"x\"\n")
            .expect("write corvid.toml");
        let source = project.join("src").join("main.cor");
        std::fs::create_dir_all(source.parent().unwrap()).unwrap();
        std::fs::write(&source, "agent main() -> Int:\n    return 0\n").unwrap();

        let refusals = [
            http_egress_policy_from(None, &source).err(),
            http_egress_policy_from(Some("api.example.com"), &source).err(),
            load_mcp_servers(&source).err(),
            load_http_trust(&source).err(),
            load_rag_embedder(&source).err(),
            load_recorded_answers(&source).err(),
            answers_dir_for(&source).err(),
            apply_project_config(corvid_runtime::Runtime::builder(), &source).err().map(|error| error.to_string()),
        ];
        for (index, refusal) in refusals.into_iter().enumerate() {
            let refusal = refusal.unwrap_or_else(|| panic!("loader {index} read a file that does not parse as no file"));
            assert!(refusal.contains("corvid.toml` cannot be read at line "), "loader {index}: {refusal}");
            assert!(refusal.contains("Fix the file so it parses"), "loader {index}: {refusal}");
        }
    }

    /// No `corvid.toml` at all is still the unset policy, not a refusal.
    #[test]
    fn no_corvid_toml_is_still_the_unset_policy() {
        let tmp = tempfile::tempdir().expect("tmp");
        let source = tmp.path().join("main.cor");
        std::fs::write(&source, "agent main() -> Int:\n    return 0\n").unwrap();
        assert!(!http_egress_policy_from(None, &source).expect("no file is not an error").is_configured());
        assert!(load_mcp_servers(&source).expect("no file is not an error").is_empty());
        assert!(apply_project_config(corvid_runtime::Runtime::builder(), &source).is_ok());
    }
}

/// The env-driven LLM wiring every Corvid entry point shares:
/// `CORVID_MODEL` default, the test mock adapter, provider adapters
/// from API-key env vars, and the local Ollama fallback. `corvid
/// run` always had this; `corvid serve` shipped WITHOUT it, so
/// served apps could not call models at all — every entry point
/// must wire models identically.
pub fn apply_env_llm_wiring(builder: corvid_runtime::RuntimeBuilder, switches: &HonouredSwitches) -> corvid_runtime::RuntimeBuilder {
    apply_model_wiring(builder, None, switches)
}

/// The one way a runtime answers model calls: `corvid run`, `corvid act`,
/// `corvid test`, `corvid eval`, `corvid serve` and jobs all build theirs
/// here. In order, since the first adapter that handles a model wins:
/// - the test stand-in, when the command honours `CORVID_TEST_MOCK_LLM`;
/// - B21's recorded answers, when `answers` is given, so no call reaches a
///   provider;
/// - the providers whose keys are set, an OpenAI-compatible endpoint, and
///   a local Ollama.
///
/// `switches` is the command's one decision about the test switches
/// (`corvid_runtime::test_switches::decide`). Nothing here reads a test
/// switch from the environment, so a command that did not decide passes
/// [`HonouredSwitches::none`] and honours none. The tool stand-ins the
/// decision honours are registered here too.
pub fn apply_model_wiring(
    builder: corvid_runtime::RuntimeBuilder,
    answers: Option<std::sync::Arc<corvid_runtime::llm::recorded::RecordedAnswers>>,
    switches: &HonouredSwitches,
) -> corvid_runtime::RuntimeBuilder {
    // The one wiring native code takes too (first run offline F3b).
    corvid_runtime::llm::providers::with_model_wiring(builder.tool_stand_ins(switches), answers, switches)
}
