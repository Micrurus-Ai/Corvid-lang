use corvid_driver::{
    replay_runtime_builder, run_fresh_from_source_async, run_replay_from_source_with_builder_async,
    ReplayMode,
};
use corvid_runtime::{TraceHarnessMode, TraceHarnessRequest, TraceHarnessRun};
use std::path::Path;

pub(super) async fn dispatch_harness_request(
    source_path: &Path,
    request: TraceHarnessRequest,
) -> Result<TraceHarnessRun, corvid_runtime::RuntimeError> {
    match request.mode {
        TraceHarnessMode::Replay => {
            dispatch_replay(source_path, &request.trace_path, ReplayMode::Plain).await
        }
        TraceHarnessMode::Differential { model } => {
            dispatch_replay(
                source_path,
                &request.trace_path,
                ReplayMode::Differential(model),
            )
            .await
        }
        TraceHarnessMode::RecordCurrent => {
            dispatch_record_current(source_path, &request.trace_path, &request.emit_dir).await
        }
    }
}

/// Runs the agent + args recorded in `trace_path` against the
/// current source, writing a fresh trace under `emit_dir`. Uses the
/// same env-driven runtime builder the Replay path uses — real LLM
/// adapters, real approver, real tools — so the promoted trace is an
/// honest recording of the current code, not a mock replay. Returns
/// a `TraceHarnessRun` whose `emitted_trace_path` is the new `.jsonl`
/// the harness will atomically move over the original.
async fn dispatch_record_current(
    source_path: &Path,
    trace_path: &Path,
    emit_dir: &Path,
) -> Result<TraceHarnessRun, corvid_runtime::RuntimeError> {
    let base_builder = runtime_builder_for(source_path, trace_path)?;
    let emitted = run_fresh_from_source_async(trace_path, source_path, emit_dir, base_builder)
        .await
        .map_err(|err| corvid_runtime::RuntimeError::ReplayTraceLoad {
            path: trace_path.to_path_buf(),
            message: format!("fresh-run for promote failed: {err:#}"),
        })?;

    Ok(TraceHarnessRun {
        final_output: None,
        ok: true,
        error: None,
        emitted_trace_path: emitted,
        differential_report: None,
    })
}

async fn dispatch_replay(
    source_path: &Path,
    trace_path: &Path,
    mode: ReplayMode,
) -> Result<TraceHarnessRun, corvid_runtime::RuntimeError> {
    let base_builder = runtime_builder_for(source_path, trace_path)?;
    let outcome =
        run_replay_from_source_with_builder_async(trace_path, source_path, mode, base_builder)
            .await
            .map_err(|err| corvid_runtime::RuntimeError::ReplayTraceLoad {
                path: trace_path.to_path_buf(),
                message: format!("{err:#}"),
            })?;

    let final_output = outcome.result_value.as_ref().map(|v| {
        // Reuse corvid-vm's value_to_json is not accessible from
        // here; the runtime crate hands back a Value (from its own
        // re-export). The harness needs a serde_json::Value for its
        // final_output field. Best-effort stringify + parse cycle;
        // for v1 this is adequate since the harness compares
        // structural output, not byte identity.
        serde_json::to_value(format!("{v:?}")).unwrap_or(serde_json::Value::Null)
    });

    // Behavioral drift is the harness's SIGNAL, not a failure of
    // the harness — surface it as the typed divergence error so the
    // verdict classifies Diverged.
    if let Some(divergence) = outcome.divergence {
        return Err(corvid_runtime::RuntimeError::ReplayDivergence(divergence));
    }

    Ok(TraceHarnessRun {
        final_output,
        ok: outcome.ran_cleanly(),
        error: outcome.result_error.clone(),
        emitted_trace_path: trace_path.to_path_buf(),
        differential_report: outcome.differential_report,
    })
}

/// The runtime every replay starts from ([`replay_runtime_builder`]), so
/// a promoted or replayed trace reaches the models and recorded answers
/// `corvid run` reaches. A project whose `answers` line cannot be read is
/// reported against the trace being run.
fn runtime_builder_for(
    source_path: &Path,
    trace_path: &Path,
) -> Result<corvid_runtime::RuntimeBuilder, corvid_runtime::RuntimeError> {
    replay_runtime_builder(source_path).map_err(|err| corvid_runtime::RuntimeError::ReplayTraceLoad {
        path: trace_path.to_path_buf(),
        message: format!("{err:#}"),
    })
}
