//! C-ABI bridge exposed to compiled Corvid binaries.
//!
//! Compiled binaries emitted by `corvid-codegen-cl` are C-main programs
//! that need to call into Rust for anything involving tokio or the
//! Corvid `Runtime` (tool dispatch, prompt dispatch, approves, tracing).
//! This module is the only bridge between those two worlds.
//!
//! # Safety rationale
//!
//! The rest of the crate lives under `#![deny(unsafe_code)]`. This
//! module opts out because FFI fundamentally requires raw-pointer
//! handling — there is no safe Rust way to expose a `pub extern "C"`
//! surface. Every `unsafe` block in this file is paired with a SAFETY:
//! comment describing the precondition the caller must uphold.
//!
//! # Contract with compiled code
//!
//! The compiled binary's codegen-emitted `main` calls exactly one
//! bridge function at startup:
//!
//!   `corvid_runtime_init()` — constructs the multi-thread tokio
//!   Runtime and the `corvid_runtime::Runtime`, stores both behind
//!   a global `AtomicPtr`. **Called exactly once, eagerly, before any
//!   other bridge call.** No lazy init — if a bridge function runs
//!   before `corvid_runtime_init` has returned, it panics loudly
//!   rather than silently initialising on first access.
//!
//! At program exit the codegen-emitted main calls
//! `corvid_runtime_shutdown()` which drops both runtimes cleanly.
//!
//! # Why multi-thread tokio
//!
//! Single-threaded current-thread runtime starts faster (~0ms vs
//! ~5-10ms) but can't give Corvid a production-grade concurrency story
//! once streaming and multi-agent support land.
//! Design decision from the native runtime bring-up discussion (dev-log Day 30):
//! pay the startup tax now so Corvid ships on a runtime that matches
//! the GP-language positioning from day one, rather than swapping
//! runtimes mid-roadmap.

#![allow(unsafe_code)]
// Every file under the bridge says why each `unsafe` block is sound.
#![deny(clippy::undocumented_unsafe_blocks)]

use crate::abi::CorvidString;
use crate::errors::RuntimeError;

mod equality;
mod list_sort;
mod number_text;
mod number_method_exports;
mod stop_place;
pub use stop_place::{stop_place_record, STOP_PLACE_HEADER_BYTES};
mod rule_check_exports;
pub(crate) mod outage;
mod durable_job;
pub use durable_job::WORKER_HOLDS_INPUT_ENV;
mod python_host_exports;
mod server_start_exports;
mod run_check_exports;
mod run_progress_exports;
pub use run_check_exports::RUN_CHECK_ENV;
mod private_dir_exports;
pub use private_dir_exports::PRIVATE_DIR_ENV;
mod process_end;
pub mod build_mark;
mod job_runner_exports;
mod entry_argument_exports;
mod start_tables;
// A streaming agent's body runs as a coroutine, which needs corosensei.
#[cfg(not(any(all(windows, target_arch = "aarch64"), target_family = "wasm")))]
mod generator_stream;
/// Where corosensei has no backend (Windows on Arm, WebAssembly), native
/// code is refused by name, so no streaming agent is ever compiled and
/// none of this is reached. The stream object still names these types, so
/// they exist, and no value of the stream can be made.
#[cfg(any(all(windows, target_arch = "aarch64"), target_family = "wasm"))]
mod generator_stream {
    pub(crate) enum Step {
        Item(i64),
        Ended,
        Failed,
    }

    /// A streaming agent's stream, of which there are none on this target.
    pub(crate) enum GeneratorStream {}

    impl GeneratorStream {
        pub(crate) fn next(&mut self) -> Step {
            match *self {}
        }
    }
}
mod route_runner_exports;
mod upload_route_exports;
mod media_answer_exports;
mod webhook_delivery_exports;
pub use webhook_delivery_exports::{ROUTE_HEADERS_ENV, WEBHOOKS_CHECK_ENV};
mod live_runner_exports;
pub use live_runner_exports::{FORM_ERROR_ENV, LIVE_ENV};
mod live_listen_exports;
pub use live_listen_exports::{LIVE_LISTEN_ENV, SESSION_LINE};
mod ready_check_exports;
pub use ready_check_exports::READY_CHECK_ENV;
mod contract_check_exports;
mod server_entry_check_exports;
pub use contract_check_exports::CONTRACT_CHECK_ENV;
mod action_caller_exports;
mod action_endpoint_exports;
mod retried_call_exports;
mod approval_wait_exports;
mod approval_endpoint_exports;
pub use approval_endpoint_exports::APPROVALS_ENV;
mod delegation_endpoint_exports;
pub use delegation_endpoint_exports::DELEGATIONS_ENV;
mod assistant_endpoint_exports;
pub use assistant_endpoint_exports::ASSISTANT_ENV;
pub mod held_run_exports;
mod held_record_exports;
pub use approval_wait_exports::{corvid_route_hold_argument, corvid_route_join_waiting};
mod browser_answer_exports;
mod form_exports;
pub use action_endpoint_exports::{ACTIVITY_ENDED_LINE, ACTIVITY_END_CALLER_LEFT_ENV, ACTIVITY_END_ITEMS_ENV, ACTIVITY_LINE, ADMITTED_LINE, RETURNED_ERROR_LINE, RETURNED_REFUSAL_MARK};
pub use retried_call_exports::{KEEP_ANSWER_ENV, KEEP_LINE};
pub use upload_route_exports::HELD_UPLOADS_CHECK_ENV;
pub use approval_wait_exports::KEPT_UPLOADS_CHECK_ENV;
pub use route_runner_exports::{ANSWER_LINE, BAD_REQUEST_EXIT, COMMITTED_LINE, FORBIDDEN_EXIT, REPORT_COMMITS_ENV, RUN_LINE, ANSWER_EXIT, RUN_ACTION_EXIT, UNAUTHENTICATED_EXIT};
pub(crate) mod last_failure;
pub(crate) mod library_lock;
mod row_scope;
mod agent_frame_exports;
pub(crate) mod declared_risk;
pub(crate) mod budget_exports;
// Where corosensei has a backend; see the dependency in Cargo.toml.
#[cfg(not(any(all(windows, target_arch = "aarch64"), target_family = "wasm")))]
pub mod arm_scheduler;
#[cfg(not(any(all(windows, target_arch = "aarch64"), target_family = "wasm")))]
pub mod work_stack;
#[cfg(not(any(all(windows, target_arch = "aarch64"), target_family = "wasm")))]
pub mod parallel_run;
mod waiting;
pub use waiting::{before_model_call, before_tool_call, wait};
pub(crate) use waiting::on_an_arm;
mod secret_object;
mod db_handle_object;
mod json_value_object;
mod json_builder_object;
pub mod tensor_object;
pub mod model_exports;
mod media_exports;
mod response_exports;
mod approval_exports;
mod bytes;
// Phase 33S0: scaffolded modules for the executing I/O surfaces.
// The actual extern "C" entry points land in 33S1 (io), 33S2
// (http), 33S3 (db). The modules exist now so the per-surface
// slices have a settled home and the `SurfaceNotImplemented`
// helper is reachable from regression tests.
mod currency;
pub mod db_exports;
pub mod json_builder_exports;
mod decimal;
mod http_exports;
mod io_exports;
mod llm_dispatch;
mod native_scalar;
mod prompt_conversation;
mod prompt_exports;
mod prompt_functions_native;
mod prompt_stream_object;
mod stream_fan_out;
mod state;
mod refinement_hold;
mod request_deadline;
pub mod rule_budget;
mod library_float_arguments;
pub mod call_depth;
mod rule_refusal;
mod rule_to_ask;
mod rule_entries;
mod decoded_rules;
mod strings;
mod table_exports;
mod atomic_exports;
mod text;
mod text_rule;
mod time;
mod tokio_handle;
mod tool_iter;
mod text_reads_as_its_type;
mod typed_json;
pub use approval_exports::{corvid_approve_sync, corvid_citation_check};
pub use prompt_conversation::{corvid_prompt_images_count, corvid_prompt_images_in_text};
pub use prompt_exports::{corvid_prompt_call_typed, corvid_prompt_rollout_variant, corvid_prompt_select_by_requirements};
pub(crate) use state::bridge;
pub use state::{
    corvid_bench_approval_wait_ns, corvid_bench_json_bridge_ns, corvid_bench_mock_dispatch_ns,
    corvid_bench_prompt_wait_ns, corvid_bench_tool_wait_ns, corvid_bench_trace_overhead_ns,
    corvid_library_declared, corvid_runtime_embed_init_default, corvid_runtime_init,
    corvid_runtime_probe, corvid_runtime_shutdown, runtime,
};
pub(crate) use state::{bridge_if_initialized, embedded_start};
use state::{record_json_bridge_ns, BridgeState};
pub(crate) use strings::{borrow_corvid_string, read_corvid_string};
pub use strings::{
    corvid_free_string, corvid_string_into_cstr, release_string, string_from_rust,
    string_from_static_str,
};
pub use tokio_handle::{tokio_handle, PYTHON_CHECK_ENV};
use tokio_handle::{build_corvid_runtime, build_embedded_corvid_runtime, build_tokio_runtime};
pub use tool_iter::iter_registered_tools;
pub(crate) use tool_iter::record_registered_tool_count;

/// Tool-call bridge for the narrow case `fn(no args) -> Int`.
///
/// Compiled Corvid code that resolved a tool call to an agent-scope
/// `IrCallKind::Tool` emits a call to this function with the tool name
/// as a pointer + length. We call into the runtime's `call_tool` via
/// `block_on` and return the resulting Int.
///
/// Arguments JSON is hardcoded to `[]` here — the typed bridge ships
/// the generalised bridge with full argument + return-type marshalling
/// via `serde_json`. This narrow version exists so the parity harness
/// can exercise the async path end-to-end before the typed bridge lands.
///
/// Error conventions:
///
/// - Tool not found → returns `i64::MIN` and prints a diagnostic on stderr.
///   `i64::MIN` is a sentinel because it's the one `i64` value that
///   overflows Corvid's Int (negating it traps), so no valid Corvid
///   tool result can collide with it.
/// - Tool returns non-integer JSON → returns `i64::MIN` with stderr.
/// - Tool returns error → returns `i64::MIN` with stderr.
///
/// # Safety
///
/// `name_ptr` must point to `name_len` valid UTF-8 bytes the caller
/// keeps alive for the duration of the call. The runtime bridge must
/// have been initialised via `corvid_runtime_init` first.
#[no_mangle]
pub unsafe extern "C" fn corvid_tool_call_sync_int(name_ptr: *const u8, name_len: usize) -> i64 {
    // SAFETY: Caller contract — pointer + length describe valid UTF-8
    // bytes alive for the call. Empty name is handled by the `is_null`
    // check rather than slicing into a null pointer.
    let name: &str = unsafe {
        if name_ptr.is_null() || name_len == 0 {
            say!("corvid_tool_call_sync_int: null/empty tool name");
            return i64::MIN;
        }
        let name_bytes = std::slice::from_raw_parts(name_ptr, name_len);
        match std::str::from_utf8(name_bytes) {
            Ok(s) => s,
            Err(e) => {
                say!("corvid_tool_call_sync_int: invalid UTF-8 in tool name: {e}");
                return i64::MIN;
            }
        }
    };

    let state = bridge();
    let runtime = state.corvid_runtime();
    let name_owned = name.to_string();

    // The call runs on the multi-thread tokio runtime; this thread waits
    // for it, and on a parallel arm lets the other arms run meanwhile.
    let result = wait(&state.tokio_handle(), async move { runtime.call_tool(&name_owned, Vec::new()).await });

    match result {
        Ok(value) => match value.as_i64() {
            Some(n) => {
                if n == i64::MIN {
                    say!(
                        "corvid_tool_call_sync_int: tool `{name}` returned i64::MIN which collides with the error sentinel"
                    );
                    i64::MIN
                } else {
                    n
                }
            }
            None => {
                say!(
                    "corvid_tool_call_sync_int: tool `{name}` returned non-integer JSON: {value}"
                );
                i64::MIN
            }
        },
        Err(e) => {
            stop_if_replay_failed(
                &format!("corvid_tool_call_sync_int: tool `{name}` failed"),
                &e,
            );
            say!("corvid_tool_call_sync_int: tool `{name}` error: {e}");
            i64::MIN
        }
    }
}

// ------------------------------------------------------------
// Public helpers used by `#[tool]`-generated wrappers and the
// Cranelift codegen. Not part of the C ABI — ordinary Rust surface
// consumed by compile-time-generated code.
// ------------------------------------------------------------

/// Stops the program when `err` is a replay that cannot go on (a trace
/// that does not load, a divergence, a mutation that does not fit),
/// through the same failure path as every other native failure: the
/// message on standard error and the failure exit. A panic here would
/// cross the C boundary and abort with the toolchain's own line.
pub(crate) fn stop_if_replay_failed(context: &str, err: &RuntimeError) {
    if matches!(
        err,
        RuntimeError::ReplayTraceLoad { .. }
            | RuntimeError::ReplayDivergence(_)
            | RuntimeError::InvalidReplayMutation { .. }
    ) {
        outage::stop_program(&format!("{context}: {err}"), None);
    }
}

// ------------------------------------------------------------

/// Whether this run is recorded in the one file the environment names
/// (`crate::trace_switch`), which other runs may share.
pub(super) fn recorded_in_a_named_file() -> bool {
    crate::trace_switch::Recording::from_environment().is_ok_and(|recording| recording.file().is_some())
}

// ------------------------------------------------------------
// Internal helpers (safe Rust, no FFI).
// ------------------------------------------------------------
