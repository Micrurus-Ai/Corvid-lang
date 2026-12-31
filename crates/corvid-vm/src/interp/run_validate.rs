use super::Interpreter;
use crate::env::Env;
use crate::errors::{InterpError, InterpErrorKind};
use crate::step::{StepController, StepEvent, StepMode};
use crate::value::{value_confidence, StructValue, Value};
use corvid_ast::Span;
use corvid_ir::{IrAgent, IrFile};
use corvid_resolve::{DefId, LocalId};
use corvid_runtime::{Runtime, RuntimeError, TraceEvent};
use std::sync::Arc;
/// Public entry point: run `agent_name` with `args` against `runtime`.
///
/// The runtime owns tool/LLM/approval dispatch and tracing. Pass a
/// minimal runtime built via `Runtime::builder().build()` for tests
/// that don't exercise external calls.
pub async fn run_agent(
    ir: &IrFile,
    agent_name: &str,
    args: Vec<Value>,
    runtime: &Runtime,
) -> Result<Value, InterpError> {
    run_agent_with_env(ir, agent_name, args, runtime)
        .await
        .map(|(value, _env)| value)
}

pub async fn run_agent_with_env(
    ir: &IrFile,
    agent_name: &str,
    args: Vec<Value>,
    runtime: &Runtime,
) -> Result<(Value, Env), InterpError> {
    run_configured(ir, agent_name, args, runtime, None).await.map(|(value, env, _)| (value, env))
}

/// Run a route's handler: its result, and the refusal its page was
/// returned with, when it returned one with `return status 422 <page>`.
/// The refusal is this run's own, read from the run that returned it.
pub async fn run_agent_answering_page(
    ir: &IrFile,
    agent_name: &str,
    args: Vec<Value>,
    runtime: &Runtime,
) -> Result<(Value, Option<u16>), InterpError> {
    run_configured(ir, agent_name, args, runtime, None).await.map(|(value, _env, status)| (value, status))
}

/// Run a `live` declaration's query agent reading only the rows `written`
/// names (live L2): its query keeps its own condition and order, and the
/// database decides which written rows still match.
pub async fn run_agent_reading_written_rows(
    ir: &IrFile,
    agent_name: &str,
    args: Vec<Value>,
    runtime: &Runtime,
    written: super::tables::WrittenKeys,
) -> Result<Value, InterpError> {
    run_configured(ir, agent_name, args, runtime, Some(Arc::new(written)))
        .await
        .map(|(value, _env, _)| value)
}

/// Run `agent`, one of `ir`'s agents, with `args`: for a caller that has
/// already found the agent by more than its name, as a durable job's
/// executor finds an imported agent by its module, where another file may
/// declare an agent of the same name.
pub async fn run_this_agent(
    ir: &IrFile,
    agent: &IrAgent,
    args: Vec<Value>,
    runtime: &Runtime,
) -> Result<Value, InterpError> {
    run_found(ir, agent, args, runtime, None).await.map(|(value, _env, _)| value)
}

async fn run_configured(
    ir: &IrFile,
    agent_name: &str,
    args: Vec<Value>,
    runtime: &Runtime,
    written_keys: Option<Arc<super::tables::WrittenKeys>>,
) -> Result<(Value, Env, Option<u16>), InterpError> {
    let agent = ir
        .agents
        .iter()
        .find(|a| a.name == agent_name)
        .ok_or_else(|| {
            InterpError::new(
                InterpErrorKind::DispatchFailed(format!("no agent named `{agent_name}`")),
                Span::new(0, 0),
            )
        })?;
    run_found(ir, agent, args, runtime, written_keys).await
}

async fn run_found(
    ir: &IrFile,
    agent: &IrAgent,
    args: Vec<Value>,
    runtime: &Runtime,
    written_keys: Option<Arc<super::tables::WrittenKeys>>,
) -> Result<(Value, Env, Option<u16>), InterpError> {
    let agent_name = agent.name.as_str();
    let json_args = recorded_run_args(ir, agent, &args)?;
    runtime
        .prepare_run(agent_name, &json_args)
        .map_err(|e| InterpError::new(InterpErrorKind::Runtime(e), Span::new(0, 0)))?;
    prepare_model_backends(ir, runtime)?;

    runtime.tracer().emit(TraceEvent::RunStarted {
        ts_ms: corvid_runtime::now_ms(),
        run_id: runtime.tracer().run_id().to_string(),
        agent: agent_name.to_string(),
        args: json_args,
    });

    let mut interp = Interpreter::new(ir, runtime);
    interp.written_keys = written_keys;
    let bind_result = interp.bind_params(agent, args);
    let producers = crate::value::RunProducers::new();
    let outcome = match bind_result {
        Ok(()) => super::out_of_time::within_its_limit(runtime, producers.scope(interp.run_body(agent)))
            .await
            .map(|value| (value, interp.env.clone())),
        Err(e) => Err(e),
    };

    let page_status = interp.page_status;

    // A stream the body left early is recorded when its producer stops;
    // the run is not complete until it has.
    producers.settle().await;
    end_run(ir, agent, runtime, outcome).map(|(value, env)| (value, env, page_status))
}

/// Run an agent with step-through control. The `hook` receives events at
/// tool/prompt/approval/agent-call boundaries (and optionally at every
/// statement) and decides whether to continue, override, or abort.
pub async fn run_agent_stepping(
    ir: &IrFile,
    agent_name: &str,
    args: Vec<Value>,
    runtime: &Runtime,
    hook: Arc<dyn crate::step::StepHook>,
    mode: StepMode,
) -> Result<(Value, Env), InterpError> {
    let agent = ir
        .agents
        .iter()
        .find(|a| a.name == agent_name)
        .ok_or_else(|| {
            InterpError::new(
                InterpErrorKind::DispatchFailed(format!("no agent named `{agent_name}`")),
                Span::new(0, 0),
            )
        })?;

    let json_args = recorded_run_args(ir, agent, &args)?;
    runtime
        .prepare_run(agent_name, &json_args)
        .map_err(|e| InterpError::new(InterpErrorKind::Runtime(e), Span::new(0, 0)))?;
    prepare_model_backends(ir, runtime)?;

    runtime.tracer().emit(TraceEvent::RunStarted {
        ts_ms: corvid_runtime::now_ms(),
        run_id: runtime.tracer().run_id().to_string(),
        agent: agent_name.to_string(),
        args: json_args,
    });

    let mut interp = Interpreter::new(ir, runtime);
    interp.stepper = Some(StepController::new(hook, mode));
    let bind_result = interp.bind_params(agent, args);
    let producers = crate::value::RunProducers::new();
    let outcome = match bind_result {
        Ok(()) => producers
            .scope(interp.run_body(agent))
            .await
            .map(|value| (value, interp.env.clone())),
        Err(e) => Err(e),
    };

    let _ = interp
        .maybe_yield(StepEvent::Completed {
            agent_name: agent_name.to_string(),
            ok: outcome.is_ok(),
            result: outcome.as_ref().ok().map(|(v, _)| v.clone()),
            result_confidence: outcome.as_ref().ok().map(|(v, _)| value_confidence(v)),
            error: outcome.as_ref().err().map(|e| e.to_string()),
        })
        .await;

    // A stream the body left early is recorded when its producer stops;
    // the run is not complete until it has.
    producers.settle().await;
    end_run(ir, agent, runtime, outcome)
}

/// Pre-bind specific locals and run an agent. Used by tests that want
/// to inject pre-built struct parameters bypassing the parameter list.
pub async fn bind_and_run_agent(
    ir: &IrFile,
    agent_name: &str,
    params_with_values: Vec<(LocalId, Value)>,
    fallback_args: Vec<Value>,
    runtime: &Runtime,
) -> Result<Value, InterpError> {
    if params_with_values.is_empty() {
        return run_agent(ir, agent_name, fallback_args, runtime).await;
    }
    let agent = ir
        .agents
        .iter()
        .find(|a| a.name == agent_name)
        .ok_or_else(|| {
            InterpError::new(
                InterpErrorKind::DispatchFailed(format!("no agent named `{agent_name}`")),
                Span::new(0, 0),
            )
        })?;
    let mut interp = Interpreter::new(ir, runtime);
    for (id, v) in params_with_values {
        if let Some(param) = agent.params.iter().find(|param| param.local_id == id) {
            Interpreter::check_grounded_argument(ir, param, &v)?;
        }
        interp.env.bind(id, v);
    }
    interp.run_body(agent).await
}

/// Build a struct `Value` from field name → value pairs. Convenience used
/// by tests to construct struct arguments to inject into agent runs.
pub fn build_struct(
    type_id: DefId,
    type_name: &str,
    fields: impl IntoIterator<Item = (String, Value)>,
) -> Value {
    Value::Struct(StructValue::new(type_id, type_name.to_string(), fields))
}

fn should_validate_run_completion(outcome: &Result<(Value, Env), InterpError>) -> bool {
    !matches!(
        outcome,
        Err(InterpError {
            kind: InterpErrorKind::Runtime(
                RuntimeError::ReplayDivergence(_)
                    | RuntimeError::ReplayTraceLoad { .. }
            ),
            ..
        })
    )
}

/// A run's arguments as its trace records them (see
/// `tool_json::recorded_value_json`), what native code records.
fn recorded_run_args(ir: &IrFile, agent: &corvid_ir::IrAgent, args: &[Value]) -> Result<Vec<serde_json::Value>, InterpError> {
    let types: std::collections::HashMap<_, _> = ir.types.iter().map(|ty| (ty.id, ty)).collect();
    Ok(agent
        .params
        .iter()
        .zip(args)
        .map(|(param, value)| super::tool_json::recorded_value_json(value, &param.ty, &types))
        .collect())
}

/// A run's result as its trace records it, by the agent's declared
/// return type.
fn recorded_run_result(ir: &IrFile, agent: &corvid_ir::IrAgent, value: &Value) -> Result<serde_json::Value, InterpError> {
    let types: std::collections::HashMap<_, _> = ir.types.iter().map(|ty| (ty.id, ty)).collect();
    Ok(super::tool_json::recorded_value_json(value, &agent.return_ty, &types))
}

/// Load the engine each imported model runs on before the program starts
/// (Native model inference N5a), so an ONNX Runtime library that cannot be
/// loaded stops the run before anything happens, never at a prediction
/// part way through. A replay takes every prediction from its trace, so it
/// loads none.
fn prepare_model_backends(ir: &IrFile, runtime: &Runtime) -> Result<(), InterpError> {
    if runtime.is_replay_mode() {
        return Ok(());
    }
    for import in &ir.imports {
        if let Some(corvid_models::LoadedModel::Tensors(file)) = &import.model {
            file.prepare_backend().map_err(|error| {
                InterpError::new(
                    InterpErrorKind::Runtime(corvid_runtime::RuntimeError::LocalModelFailed {
                        model: import.alias.clone().unwrap_or_default(),
                        message: error.to_string(),
                    }),
                    Span::new(0, 0),
                )
            })?;
        }
    }
    Ok(())
}

/// End the run: check its end against a replay, when it should be, and
/// record it. A run whose entry agent returns a stream ends when the
/// stream does, so the calls made while it is read belong to the run, in
/// the trace and on replay, rather than coming after its end.
fn end_run(
    ir: &IrFile,
    agent: &corvid_ir::IrAgent,
    runtime: &Runtime,
    outcome: Result<(Value, Env), InterpError>,
) -> Result<(Value, Env), InterpError> {
    let result_json = match &outcome {
        Ok((value, _)) => Some(recorded_run_result(ir, agent, value)?),
        Err(_) => None,
    };
    if let Ok((Value::Stream(stream), _)) = &outcome {
        let runtime = runtime.clone();
        stream.on_end(Box::new(move |error| {
            let result = if error.is_none() { result_json.as_ref() } else { None };
            complete_run(&runtime, error.is_none(), result, error.as_deref(), true)
        }));
        return outcome;
    }
    let error_text = outcome.as_ref().err().map(InterpError::as_recorded);
    complete_run(runtime, outcome.is_ok(), result_json.as_ref(), error_text.as_deref(), should_validate_run_completion(&outcome))?;
    outcome
}

/// Check the run's end against a replay, when it should be, and record it.
fn complete_run(
    runtime: &Runtime,
    ok: bool,
    result: Option<&serde_json::Value>,
    error: Option<&str>,
    validate: bool,
) -> Result<(), InterpError> {
    if validate {
        runtime
            .complete_run(ok, result, error)
            .map_err(|e| InterpError::new(InterpErrorKind::Runtime(e), Span::new(0, 0)))?;
    }
    runtime.tracer().emit(TraceEvent::RunCompleted {
        ts_ms: corvid_runtime::now_ms(),
        run_id: runtime.tracer().run_id().to_string(),
        ok,
        result: result.cloned(),
        error: error.map(str::to_string),
    });
    Ok(())
}
