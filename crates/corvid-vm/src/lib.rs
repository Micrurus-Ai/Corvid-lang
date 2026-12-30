//! Tree-walking interpreter for the Corvid IR.
//!
//! Two roles:
//!
//! 1. **Dev tier.** During development, `corvid run` dispatches through this
//!    interpreter so changes show up without a native recompile step.
//! 2. **Correctness oracle.** Once the Cranelift native compiler is in
//!    flight, compiler output is validated against interpreter output
//!    for every fixture — which is why this tier is async-native, matching
//!    the future native runtime instead of taking the easier sync route.
//!
//! Side-effecting work (tool dispatch, LLM calls, approvals, tracing) is
//! delegated to `corvid-runtime`. The interpreter converts between
//! `Value` and `serde_json::Value` at the boundary (`crate::conv`).
//!
//! See `ARCHITECTURE.md` §4 (pipeline).

#![forbid(unsafe_code)]

pub mod approver_engine;
pub mod caller_value;
pub mod conv;
pub mod cycle_collector;
/// Effect-aware `parallel` profiles. The walk is `corvid_ir::parallel_profile`,
/// shared with native code; the guarantee id is the runtime's.
pub mod parallel_profile {
    pub use corvid_ir::parallel_profile::*;
    pub use corvid_runtime::parallel_group::GUARANTEE_ID_PARALLEL_CANCELLATION_REVERSIBILITY;
}
pub mod public_json;
pub mod printed_result;
pub mod env;
pub mod errors;
pub mod interp;
pub mod jobs;
pub mod repl_display;
pub mod schema;
pub mod step;
pub mod upload;
pub mod value;

pub use caller_value::caller_value;
pub use conv::{json_to_argument, json_to_value, value_to_json, ConvError};
pub use printed_result::printed_result;
pub use public_json::{
    decode_public_json, decode_public_json_every_refusal, decode_public_json_parameter_every_refusal, decode_public_json_text, encode_public_json, encode_public_json_text, JsonDecodeError,
    UnknownFields,
};
pub use cycle_collector::collect_cycles;
pub use env::Env;
pub use errors::{InterpError, InterpErrorKind, TestCallerRefusal};
pub use interp::{
    bind_and_run_agent, build_struct, run_agent, run_agent_answering_page, run_agent_reading_written_rows, run_agent_stepping,
    run_agent_with_env, undo_changes, rekey_table, table_presence, TablePresence, RekeyOutcome, UndoOutcome, WrittenKeys, out_of_time, evaluate_constant, decode_all_holding_rules, decode_holding_rules, has_calc_rules, hold_decoded, hold_decoded_every, AlsoRefused, RuleRefusal, RulesRefused, Undecoded,
    refused_action_form, FormField,
    run_all_tests, run_all_tests_with_options, run_test, SnapshotOptions, TestAssertionExecution,
    TestAssertionStatus, TestExecution, TestRunOptions, TraceFixtureOptions,
};
pub use jobs::{into_pool_executor, DefaultJobRuntimeExecutor, JobRuntimeExecutor};
pub use repl_display::render_value;
pub use schema::schema_for;
pub use step::{
    Checkpoint, ConfidenceGateStep, EnvSnapshot, ExecutionTrace, NoOpHook, RecordingHook, ReplayForkHook,
    StepAction, StepController, StepEvent, StepHook, StepMode, StmtKind,
};
pub use value::{
    ClosureValue, GroundedValue, ListValue, StreamValue, StructValue, Value,
};
pub use corvid_runtime::{DbHandleInner, ProvenanceChain, ProvenanceEntry, ProvenanceKind};

#[cfg(test)]
mod tests;
