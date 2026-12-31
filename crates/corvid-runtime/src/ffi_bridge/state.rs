//! Process-global bridge state: the typed `BridgeState` handle, the
//! `BRIDGE` atomic pointer it lives behind, the eager-init /
//! shutdown C-ABI entry points the codegen-emitted main bookends a
//! Corvid program with, and the `bench_*` counters that feed the
//! native runtime overhead benchmark.
//!
//! The bridge is stored as `AtomicPtr<BridgeState>` deliberately —
//! NOT a `OnceCell` or `Lazy` — because the contract with compiled
//! code is eager init: `corvid_runtime_init()` is called exactly
//! once at program startup before any other bridge function runs.
//! Bridge functions that observe a null pointer panic loudly rather
//! than silently initialising on first access.

#![deny(clippy::undocumented_unsafe_blocks)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

use crate::approvals::bench_approval_wait_ns;
use crate::llm::mock::{bench_mock_dispatch_ns, bench_prompt_wait_ns};
use crate::runtime::Runtime;
use crate::tracing::bench_trace_overhead_ns;

use super::{
    build_corvid_runtime, build_embedded_corvid_runtime, build_tokio_runtime,
    iter_registered_tools, record_registered_tool_count,
};

pub(super) static BENCH_JSON_BRIDGE_NS: AtomicU64 = AtomicU64::new(0);

pub(super) fn record_json_bridge_ns(
    start: Instant,
    prompt_wait_before: u64,
    mock_dispatch_before: u64,
) {
    let elapsed_ns = start.elapsed().as_nanos() as u64;
    let prompt_wait_ns = bench_prompt_wait_ns().saturating_sub(prompt_wait_before);
    let mock_dispatch_ns = bench_mock_dispatch_ns().saturating_sub(mock_dispatch_before);
    let residual = elapsed_ns
        .saturating_sub(prompt_wait_ns)
        .saturating_sub(mock_dispatch_ns);
    BENCH_JSON_BRIDGE_NS.fetch_add(residual, Ordering::Relaxed);
}

/// The bridge state owned for the lifetime of a compiled Corvid
/// process. Constructed eagerly by `corvid_runtime_init` and stored
/// behind the `BRIDGE` atomic pointer below. Dropped by
/// `corvid_runtime_shutdown`. The layout is private — compiled code
/// never sees the struct, only the bridge function surface.
pub struct BridgeState {
    /// Multi-thread tokio runtime. Owns the worker-thread pool.
    tokio: tokio::runtime::Runtime,
    /// The Corvid runtime — tool registry, LLM adapters, approver,
    /// tracer. Shared behind `Arc` for downstream futures to clone
    /// freely without contending on the bridge pointer.
    corvid: Arc<Runtime>,
    /// The runtime once what a served request runs with is bound to it:
    /// its held record (`super::held_record_exports`), after the route is
    /// chosen and before the handler runs, and its run's live progress
    /// (`super::run_progress_exports`), when the run is admitted for a
    /// receipt. Each binding builds on the one before.
    bound: Bound,
}

/// The bound runtime, read on every call without a lock.
///
/// A compiled agent reads the runtime on each call, so a lock here costs
/// most of a call (#1369 measured it). A binding is written at most twice
/// in a process, once per kind, at a request's start: the pointer holds
/// the newest, and each runtime it held stays alive for the process,
/// because a call may still be reading the one it replaced.
struct Bound {
    newest: std::sync::atomic::AtomicPtr<Runtime>,
    /// Writers take turns, so each binding builds on the one before.
    writing: std::sync::Mutex<()>,
}

impl Bound {
    fn new() -> Self {
        Self {
            newest: std::sync::atomic::AtomicPtr::new(std::ptr::null_mut()),
            writing: std::sync::Mutex::new(()),
        }
    }

    fn get(&self) -> Option<&Runtime> {
        let newest = self.newest.load(std::sync::atomic::Ordering::Acquire);
        // SAFETY: a non-null pointer came from `Arc::into_raw` in `bind`
        // and is never released, so it is valid for as long as `self`.
        unsafe { newest.as_ref() }
    }

    fn get_arc(&self) -> Option<Arc<Runtime>> {
        let newest = self.newest.load(std::sync::atomic::Ordering::Acquire);
        if newest.is_null() {
            return None;
        }
        // SAFETY: as in `get`; the count `bind` gave up is never taken
        // back, so adding one for this clone keeps it balanced.
        unsafe {
            Arc::increment_strong_count(newest);
            Some(Arc::from_raw(newest))
        }
    }

    fn bind(&self, base: &Runtime, change: impl FnOnce(&Runtime) -> Runtime) {
        let _turn = self.writing.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let next = Arc::new(change(self.get().unwrap_or(base)));
        self.newest.store(Arc::into_raw(next).cast_mut(), std::sync::atomic::Ordering::Release);
    }
}

impl BridgeState {
    /// A handle into the tokio runtime that async bridge calls use to
    /// `block_on`. Cheap to clone; caller does not need a handle for
    /// every call.
    pub(crate) fn tokio_handle(&self) -> tokio::runtime::Handle {
        self.tokio.handle().clone()
    }

    /// Clone of the `Arc<Runtime>` — tool/prompt bridges move this into
    /// an async block so the future doesn't borrow the bridge.
    pub(crate) fn corvid_runtime(&self) -> Arc<Runtime> {
        // `try_with`: as the process ends, after the thread's own values
        // are gone, a hook registered with `atexit` still reads the
        // runtime (a held run saying what it spent), and no arm is running.
        ARM_RUNTIME
            .try_with(|arm| arm.borrow().clone())
            .ok()
            .flatten()
            .unwrap_or_else(|| self.bound.get_arc().unwrap_or_else(|| Arc::clone(&self.corvid)))
    }

    /// `read` of the runtime [`Self::corvid_runtime`] hands out, without
    /// cloning it: a compiled agent asks on every call whether its run is
    /// traced, and two counted clones a call were most of that call's cost.
    pub(crate) fn with_corvid_runtime<R>(&self, read: impl FnOnce(&Runtime) -> R) -> R {
        let mut read = Some(read);
        if let Ok(Some(answer)) = ARM_RUNTIME.try_with(|arm| {
            arm.borrow().as_deref().map(|runtime| (read.take().expect("read once"))(runtime))
        }) {
            return answer;
        }
        (read.take().expect("read once"))(self.bound.get().unwrap_or(&self.corvid))
    }

    /// Run every later call of this process bound to `record`, what the
    /// request did (`crate::held_record`).
    pub(crate) fn bind_held_record(&self, record: Arc<crate::held_record::HeldRecord>) {
        self.bind(|runtime| runtime.with_held_record(record));
    }

    /// Run every later call of this process reporting its fan-out to
    /// `progress`, the live progress of the run it was admitted as.
    pub(crate) fn bind_run_progress(&self, progress: Arc<crate::run_progress::RunProgress>) {
        self.bind(|runtime| runtime.with_run_progress(progress));
    }

    /// Bind every later call of this process to `change` of the runtime it
    /// runs with now, keeping what an earlier binding gave it.
    fn bind(&self, change: impl FnOnce(&Runtime) -> Runtime) {
        self.bound.bind(&self.corvid, change);
    }
}

thread_local! {
    /// The runtime of the parallel arm running now on this thread, whose
    /// tracer writes that arm's own trace buffer; `None` outside an arm,
    /// where the bridge's own runtime answers.
    static ARM_RUNTIME: std::cell::RefCell<Option<Arc<Runtime>>> = const { std::cell::RefCell::new(None) };
}

/// Puts `runtime` in place as the arm runtime the bridge hands out, and
/// returns the one that was there. The arm scheduler swaps an arm's in
/// while the arm runs.
/// The runtime of the parallel arm running now, if the code running is an
/// arm. Tests read it to see which runtime an arm runs with.
#[cfg(test)]
pub(crate) fn current_arm_runtime() -> Option<Arc<Runtime>> {
    ARM_RUNTIME.with(|arm| arm.borrow().clone())
}

pub(crate) fn swap_arm_runtime(runtime: Option<Arc<Runtime>>) -> Option<Arc<Runtime>> {
    ARM_RUNTIME.with(|arm| std::mem::replace(&mut *arm.borrow_mut(), runtime))
}

/// Global pointer to the process-wide bridge state.
pub(super) static BRIDGE: AtomicPtr<BridgeState> = AtomicPtr::new(std::ptr::null_mut());

/// Read the bridge pointer and panic if init hasn't run.
pub(crate) fn bridge() -> &'static BridgeState {
    let p = BRIDGE.load(Ordering::Acquire);
    if p.is_null() {
        panic!(
            "corvid runtime bridge accessed before `corvid_runtime_init()` was called — this is a codegen bug, not a runtime issue"
        );
    }
    // SAFETY: Non-null guaranteed by the check above. Pointer was
    // published via Release store in `corvid_runtime_init`; we observe
    // via Acquire here, so all writes that happened before the store
    // are visible to us.
    unsafe { &*p }
}

/// The bridge state when `corvid_runtime_init()` has run, else `None`.
/// A binary whose program needs no async runtime never starts it, and
/// so records and replays no trace.
pub(crate) fn bridge_if_initialized() -> Option<&'static BridgeState> {
    let p = BRIDGE.load(Ordering::Acquire);
    // SAFETY: as in `bridge`; the pointer is published once by init and
    // only retired by shutdown at process exit.
    (!p.is_null()).then(|| unsafe { &*p })
}

/// Probe function. Returns 42. Smoke-test the FFI path.
#[no_mangle]
pub extern "C" fn corvid_runtime_probe() -> i64 {
    42
}

#[no_mangle]
pub extern "C" fn corvid_bench_prompt_wait_ns() -> u64 {
    bench_prompt_wait_ns()
}

#[no_mangle]
pub extern "C" fn corvid_bench_tool_wait_ns() -> u64 {
    0
}

#[no_mangle]
pub extern "C" fn corvid_bench_approval_wait_ns() -> u64 {
    bench_approval_wait_ns()
}

#[no_mangle]
pub extern "C" fn corvid_bench_mock_dispatch_ns() -> u64 {
    bench_mock_dispatch_ns()
}

#[no_mangle]
pub extern "C" fn corvid_bench_trace_overhead_ns() -> u64 {
    bench_trace_overhead_ns()
}

#[no_mangle]
pub extern "C" fn corvid_bench_json_bridge_ns() -> u64 {
    BENCH_JSON_BRIDGE_NS.load(Ordering::Relaxed)
}

/// Construct the tokio runtime + the Corvid `Runtime` and store them
/// behind the global bridge pointer. MUST be called exactly once.
#[no_mangle]
pub extern "C" fn corvid_runtime_init() -> i32 {
    if !BRIDGE.load(Ordering::Acquire).is_null() {
        panic!("corvid_runtime_init called twice");
    }

    // A configuration the runtime refuses (a model catalog that does not
    // read, connectors without their mode, a trace export without its
    // collector) stops the binary before it runs, naming it.
    let corvid = build_corvid_runtime().unwrap_or_else(|refusal| {
        say!("{refusal}");
        super::process_end::end_process(1);
    });
    let ptr = Box::into_raw(Box::new(BridgeState {
        tokio: build_tokio_runtime(),
        corvid: Arc::new(corvid),
        bound: Bound::new(),
    }));

    BRIDGE.store(ptr, Ordering::Release);

    record_registered_tool_count(register_all_inventoried_tools());

    0
}

/// Self-register every linked `#[tool]` into the runtime tool registry
/// so native codegen can dispatch a tool call through
/// `corvid_invoke_tool_*` (the unified, host-registration path) rather
/// than a link-time `__corvid_tool_<name>` symbol. Returns the count for
/// the diagnostics gauge. Called from both the standard and embedded
/// init paths; idempotent re-registration is harmless (insert-by-name).
fn register_all_inventoried_tools() -> i64 {
    let mut count: i64 = 0;
    for meta in iter_registered_tools() {
        crate::catalog_c_api::register_inventoried_tool(meta.name, meta.json_dispatch);
        count += 1;
    }
    count
}

/// Idempotent runtime init for embedded cdylib/staticlib calls, made by each
/// exported agent's wrapper: 0 once the runtime runs, or 1 when its
/// configuration is refused, and the wrapper then returns zero bits without
/// running the agent. Through `corvid_call_agent` the runtime has already
/// started, or the call returned its refusal, before the wrapper runs; a
/// host calling the exported symbol directly reads the refusal with
/// `corvid_last_failure` (LF-2c). Called outside any library call, a
/// refusal stops the program, naming it, as it always has.
#[no_mangle]
pub extern "C" fn corvid_runtime_embed_init_default() -> i32 {
    match embedded_start() {
        Ok(()) => 0,
        Err(refusal) if super::library_lock::in_outermost_direct_call() => {
            super::last_failure::record(super::outage::LibraryFailure {
                message: refusal,
                stop: super::outage::LibraryStop::Error,
            });
            1
        }
        Err(refusal) => {
            say!("{refusal}");
            super::process_end::end_process(1);
        }
    }
}

/// Start a library's runtime on its first call, or name the configuration
/// it refuses (library failures LF-2b): a model catalog that does not read,
/// connectors without their mode or allowed hosts, or a trace export
/// without its collector. Nothing is started then, so no call runs on a
/// half-started runtime; each call returns the refusal to its host, and a
/// later call starts the runtime once the host has fixed the configuration.
///
/// Then, until every table the library declares is in its database as
/// declared, each call asks, and a refusal is the call's
/// (`start_tables::library_refusal`): the host migrates and calls again.
pub(crate) fn embedded_start() -> Result<(), String> {
    start_runtime_once()?;
    match super::start_tables::library_refusal() {
        Some(refusal) => Err(refusal),
        None => Ok(()),
    }
}

/// [`embedded_start`]'s runtime, started once.
fn start_runtime_once() -> Result<(), String> {
    if !BRIDGE.load(Ordering::Acquire).is_null() {
        return Ok(());
    }
    install_library_declarations()?;
    let corvid = build_embedded_corvid_runtime()?;
    let ptr = Box::into_raw(Box::new(BridgeState {
        tokio: build_tokio_runtime(),
        corvid: Arc::new(corvid),
        bound: Bound::new(),
    }));
    match BRIDGE.compare_exchange(
        std::ptr::null_mut(),
        ptr,
        Ordering::AcqRel,
        Ordering::Acquire,
    ) {
        Ok(_) => {
            // Won the race to install the bridge: register linked tools.
            record_registered_tool_count(register_all_inventoried_tools());
            Ok(())
        }
        Err(_) => {
            // SAFETY: compare_exchange failure means we still own `ptr`.
            unsafe {
                drop(Box::from_raw(ptr));
            }
            Ok(())
        }
    }
}

/// Install the declarations the library this runtime runs in embeds (its
/// models' prices, its `traces:` block) through its exported
/// `corvid_library_declare`, before the runtime is built from them. A call
/// through `corvid_call_agent` starts the runtime before any exported
/// wrapper runs, so without this the runtime ignored them.
///
/// Every library the compiler builds exports it, and a built program has
/// started its runtime before anything reaches here, so a library without
/// it is refused by name: run on, it would answer without its declared
/// prices, `traces:`, calc rules, tables, model files and Python calls, as a
/// Windows library built before 0.2.7 did. When an exported wrapper has
/// run the function already ([`corvid_library_declared`]), as it does in
/// a host that links the library statically, nothing is looked up.
fn install_library_declarations() -> Result<(), String> {
    if LIBRARY_DECLARED.load(Ordering::Acquire) {
        return Ok(());
    }
    let symbol = corvid_abi::CORVID_LIBRARY_DECLARE_SYMBOL;
    // SAFETY: the symbol is looked up in the library this code runs in.
    let found = unsafe { crate::catalog_c_api::resolve_current_library_symbol(symbol) }.ok();
    let declare = declarations_or_refusal(found)?;
    // SAFETY: the compiler emits `corvid_library_declare` as a function
    // that takes and returns nothing.
    let declare: extern "C" fn() = unsafe { std::mem::transmute(declare) };
    declare();
    Ok(())
}

/// Set by [`corvid_library_declared`].
static LIBRARY_DECLARED: AtomicBool = AtomicBool::new(false);

/// Called last by a library's `corvid_library_declare`: its declarations
/// are installed, so the runtime need not look the function up.
#[no_mangle]
pub extern "C" fn corvid_library_declared() {
    LIBRARY_DECLARED.store(true, Ordering::Release);
}

/// The library's declaring function, or the refusal that names it missing.
fn declarations_or_refusal(found: Option<*const std::ffi::c_void>) -> Result<*const std::ffi::c_void, String> {
    found.ok_or_else(|| {
        format!(
            "this library does not export `{}`, the function that installs its declarations, so it would run without its model prices, `traces:`, calc rules, tables and Python calls. Build it again with this release of corvid.",
            corvid_abi::CORVID_LIBRARY_DECLARE_SYMBOL
        )
    })
}

/// Set when this process answers a question its server asks of it (a
/// check at start, a readiness probe) and runs no program code: such a
/// process is not a run. It sends nothing to the declared collector and
/// leaves no trace in the traces directory, which holds runs alone.
static NOT_A_RUN: AtomicBool = AtomicBool::new(false);

/// Mark this process as one that answers its server's question and is not
/// a run, so its end sends nothing to the collector.
pub(super) fn not_a_run() {
    NOT_A_RUN.store(true, Ordering::Release);
}

/// Set once a process that is not a run has removed its trace already
/// ([`not_a_run_from_now`]), so its end does not remove it again.
static TRACE_REMOVED: AtomicBool = AtomicBool::new(false);

/// [`not_a_run`], for a process that answers its server for as long as the
/// server runs, such as the runner holding its start: its trace is removed
/// now. Its end can come a moment after its server has gone, or never if it
/// is killed, and a trace of no run would sit in the traces directory
/// meanwhile.
pub(super) fn not_a_run_from_now() {
    leave_no_trace_of(&runtime());
}

/// [`not_a_run_from_now`], for a process that has built `runtime` and not
/// yet started it: nothing its end runs would find the runtime, so its
/// trace is removed here or stays.
pub(super) fn leave_no_trace_of(runtime: &Runtime) {
    not_a_run();
    let tracer = runtime.tracer();
    if tracer.is_enabled() {
        tracer.close();
        // A file the operator named holds other runs too: it is theirs, and
        // is never removed.
        if !super::recorded_in_a_named_file() {
            if let Err(e) = crate::trace_directory::remove_run(tracer.path()) {
                say!("corvid: the trace of a check that is not a run could not be removed, {}: {e}", tracer.path().display());
            }
        }
    }
    TRACE_REMOVED.store(true, Ordering::Release);
}

/// Undo [`not_a_run`]: the question this process answered first let the
/// request through, and the process runs it.
pub(super) fn a_run_after_all() {
    NOT_A_RUN.store(false, Ordering::Release);
}

/// Drop the bridge state cleanly.
#[no_mangle]
pub extern "C" fn corvid_runtime_shutdown() {
    if !BRIDGE.load(Ordering::Acquire).is_null() {
        super::atomic_exports::roll_back_left_open();
    }
    let ptr = BRIDGE.swap(std::ptr::null_mut(), Ordering::AcqRel);
    if ptr.is_null() {
        return;
    }
    // SAFETY: Pointer came from `Box::into_raw` in `corvid_runtime_init`
    // and is owned by us (we just atomically swapped it out).
    let bridge = unsafe { Box::from_raw(ptr) };
    // A tool call a `try ... timeout` gave up on may still be running on
    // the runtime; let it finish before the runtime goes away.
    crate::tools::wait_for_host_tools();
    let not_a_run = NOT_A_RUN.load(Ordering::Acquire);
    // A process that was not a run leaves no trace of one: its trace is
    // removed once the runtime that writes it is gone. A file the operator
    // named holds other runs too, and is never removed.
    let trace_to_remove = (not_a_run && !super::recorded_in_a_named_file() && !TRACE_REMOVED.load(Ordering::Acquire) && bridge.corvid.tracer().is_enabled()).then(|| bridge.corvid.tracer().path().to_path_buf());
    // The run is finished: send it to the declared collector (lineage L4).
    if let Some(exporter) = super::tokio_handle::run_exporter().filter(|_| !not_a_run) {
        let tracer = bridge.corvid.tracer().clone();
        if tracer.is_enabled() {
            if let Err(reason) = exporter.export_run_from_exit(tracer.path()) {
                say!("corvid: {reason}");
            }
        }
    }
    if let Some(path) = std::env::var_os("CORVID_REPLAY_DIFFERENTIAL_REPORT_PATH") {
        if let Err(err) = bridge
            .corvid
            .write_replay_differential_report(PathBuf::from(path))
        {
            say!("corvid replay differential report write failed: {err}");
        }
    }
    if let Some(path) = std::env::var_os("CORVID_REPLAY_MUTATION_REPORT_PATH") {
        if let Err(err) = bridge
            .corvid
            .write_replay_mutation_report(PathBuf::from(path))
        {
            say!("corvid replay mutation report write failed: {err}");
        }
    }
    // Closed before it is removed: other handles to the runtime may outlive
    // the bridge, and Windows will not delete a file one still holds open.
    super::held_record_exports::at_end();
    if trace_to_remove.is_some() {
        bridge.corvid.tracer().close();
    }
    // A run can end from inside the async runtime: a declared limit
    // reached while a prompt or a stream runs stops the process there.
    // Tokio refuses to drop a runtime from inside one, so the bridge, which
    // owns it, is dropped on a thread of its own and waited for.
    if tokio::runtime::Handle::try_current().is_ok() {
        let _ = std::thread::spawn(move || drop(bridge)).join();
    } else {
        drop(bridge);
    }
    if let Some(trace) = trace_to_remove {
        // Said, not swallowed: a trace that stays is a run nobody made in
        // the traces directory, and the reason is what fixes it.
        if let Err(e) = crate::trace_directory::remove_run(&trace) {
            say!("corvid: the trace of a check that is not a run could not be removed, {}: {e}", trace.display());
        }
    }
    crate::grounded_handles::emit_debug_leak_warning();
    crate::observation_handles::emit_debug_leak_warning();
}

/// Clone of the process-global `Arc<Runtime>`.
pub fn runtime() -> Arc<Runtime> {
    bridge().corvid_runtime()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_library_without_its_declaring_function_is_refused_by_name() {
        let refusal = declarations_or_refusal(None).expect_err("a missing function is refused");
        assert!(refusal.contains("`corvid_library_declare`"), "{refusal}");
        assert!(refusal.contains("model prices, `traces:`, calc rules, tables and Python calls"), "{refusal}");
        assert!(refusal.contains("Build it again with this release of corvid."), "{refusal}");
        let found = 1usize as *const std::ffi::c_void;
        assert_eq!(declarations_or_refusal(Some(found)), Ok(found));
    }

    #[test]
    fn a_bound_runtime_is_read_without_a_lock_and_outlives_its_replacement() {
        let base = Runtime::builder().build();
        let bound = Bound::new();
        assert!(bound.get().is_none() && bound.get_arc().is_none());

        bound.bind(&base, |now| now.with_run_progress(crate::run_progress::RunProgress::new("first")));
        let first = bound.get().unwrap();
        assert_eq!(first.run_progress().unwrap().run(), "first");

        bound.bind(&base, |now| {
            assert_eq!(now.run_progress().unwrap().run(), "first", "a binding builds on the one before");
            now.with_run_progress(crate::run_progress::RunProgress::new("second"))
        });
        assert_eq!(bound.get().unwrap().run_progress().unwrap().run(), "second");
        assert_eq!(bound.get_arc().unwrap().run_progress().unwrap().run(), "second");
        // A call still reading the runtime it started with reads it whole.
        assert_eq!(first.run_progress().unwrap().run(), "first");
    }

    #[test]
    fn probe_returns_42() {
        assert_eq!(corvid_runtime_probe(), 42);
    }

    // Note: init/shutdown tests can't run in parallel because the
    // bridge is a process-global. Kept to a single sequenced test
    // that covers both paths. Ignored by default to keep the standard
    // `cargo test` path clean of global-state mutation; run explicitly
    // with `cargo test -- --ignored init_and_shutdown_cycle`.
    #[test]
    #[ignore = "mutates the process-global BRIDGE; run with --ignored"]
    fn init_and_shutdown_cycle() {
        assert_eq!(corvid_runtime_init(), 0);
        assert!(!BRIDGE.load(Ordering::Acquire).is_null());
        // Second init must panic — verified via a separate test run;
        // can't assert here without crashing the test process. Just
        // confirm shutdown works.
        corvid_runtime_shutdown();
        assert!(BRIDGE.load(Ordering::Acquire).is_null());
        // Shutdown is idempotent — second call is a no-op, not a panic.
        corvid_runtime_shutdown();
        assert!(BRIDGE.load(Ordering::Acquire).is_null());
    }
}
