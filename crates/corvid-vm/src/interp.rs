//! Tree-walking interpreter, async edition.
//!
//! Asynchronous from the top because tool calls, prompt calls, and
//! approvals are async at the runtime boundary. The performance hit of
//! boxing recursive futures (via `async-recursion`) is the price for
//! keeping this tier behaviourally identical to the future Cranelift
//! backend, which will also be async-native. Behavioural parity is what
//! makes this interpreter useful as a correctness oracle.

/// A `match` whose every arm is its own boxed future: `boxed_arms! {
/// scrutinee => pattern => body, ... }`.
///
/// Polling a future reserves stack for the locals of every arm of its
/// `match` at once, and an unoptimized build gives each local its own
/// slot. One `async` match over every kind of statement or call held
/// about 170 kilobytes of stack per level of a program's nesting, so a
/// recursive agent a few calls deep overflowed a 2 MB thread. Boxing each
/// arm on its own means only the arm that runs is on the stack, and the
/// state it keeps across an `.await` lives on the heap.
macro_rules! boxed_arms {
    ($scrutinee:expr => $($pattern:pat $(if $guard:expr)? => $body:expr),+ $(,)?) => {
        match $scrutinee {
            $($pattern $(if $guard)? => Box::pin(async move { $body }),)+
        }
    };
}

#[path = "interp/action_caller.rs"]
mod action_caller;
#[path = "interp/effect_compose.rs"]
mod effect_compose;
#[path = "interp/expr.rs"]
mod expr;
#[path = "interp/form.rs"]
mod form;
#[path = "interp/grounding.rs"]
mod grounding;
#[path = "interp/prompt/mod.rs"]
mod prompt;
#[path = "interp/replay.rs"]
mod replay;
#[path = "interp/run_validate.rs"]
mod run_validate;
mod out_of_time;
mod constant_eval;
mod calc_rules;
#[path = "interp/rule_check.rs"]
mod rule_check;
#[path = "interp/parallel_arms.rs"]
mod parallel_arms;
#[path = "interp/stack_room.rs"]
mod stack_room;
#[path = "interp/stmt.rs"]
mod stmt;
#[path = "interp/stream_ops.rs"]
mod stream_ops;
mod tables;
mod rekey;
mod table_presence;
mod undo;
#[path = "interp/test_caller.rs"]
mod test_caller;
#[path = "interp/test_fallbacks.rs"]
mod test_fallbacks;
#[path = "interp/test_runner.rs"]
mod test_runner;
#[path = "interp/text_methods.rs"]
mod text_methods;
#[path = "interp/decimal.rs"]
mod decimal;
#[path = "interp/time.rs"]
mod time;
#[path = "interp/currency.rs"]
mod currency;
mod shown_rows;
#[path = "interp/crypto.rs"]
mod crypto;
mod tensor;
#[path = "interp/model_files.rs"]
mod model_files;
#[path = "interp/secret_tools.rs"]
mod secret_tools;
pub(crate) mod tool_json;
#[path = "interp/connector_json.rs"]
mod connector_json;
#[path = "interp/test_trace.rs"]
mod test_trace;

pub use run_validate::{
    bind_and_run_agent, build_struct, run_agent, run_agent_answering_page, run_agent_reading_written_rows, run_agent_stepping,
    run_agent_with_env, run_this_agent,
};
pub use tables::WrittenKeys;
pub use out_of_time::out_of_time;
pub use form::{refused_action_form, FormField};
pub use constant_eval::evaluate_constant;
pub use calc_rules::{decode_all_holding_rules, decode_holding_rules, has_calc_rules, hold_decoded, hold_decoded_every, AlsoRefused, RuleRefusal, RulesRefused, Undecoded};
pub use rekey::{rekey_table, RekeyOutcome};
pub use table_presence::{table_presence, TablePresence};
pub use undo::{undo_changes, UndoOutcome};
pub use test_runner::{
    run_all_tests, run_all_tests_with_options, run_test, SnapshotOptions, TestAssertionExecution,
    TestAssertionStatus, TestExecution, TestRunOptions, TraceFixtureOptions,
};

use self::expr::{
    eval_binop, eval_builtin_method, eval_json_decode, eval_json_encode, eval_literal, eval_unop, require_bool,
};
use self::grounding::{maybe_ground_tool_result, tool_has_retrieval_effect};
use crate::conv::{json_to_value, value_to_json};
use crate::env::Env;
use crate::errors::{InterpError, InterpErrorKind};
use crate::step::{self, ConfidenceGateStep, StepAction, StepController, StepEvent};
use crate::value::{
    value_confidence, BoxedValue, ClosureValue, ListValue, StreamChunk, StreamSender, Value,
};
use async_recursion::async_recursion;
use corvid_ast::{BinaryOp, ConnectorMode, Span};
use corvid_ir::{IrPattern,
    IrAgent, IrCallKind, IrConnector, IrExpr, IrExprKind, IrFile, IrFixture, IrMock, IrOperation,
    IrParam, IrPrompt, IrTool, IrType,
};
use corvid_resolve::{DefId, LocalId};
use corvid_runtime::{DbValue, Runtime};
use corvid_types::Type;
use effect_compose::{composed_confidence, default_stream_backpressure, stream_start_is_retryable};
use std::collections::HashMap;
use std::sync::Arc;

/// Control-flow outcome of evaluating a statement or block.
#[derive(Debug, Clone)]
enum Flow {
    Normal,
    Return(Value),
    Break,
    Continue,
}

#[derive(Debug, Clone)]
enum ExprFlow {
    Value(Value),
    Propagate(Value),
}

/// The deepest a budgeted evaluation may nest calls. Counted, like the
/// steps, so it does not depend on the machine; low enough that the
/// interpreter's own stack is never what stops a recursive calc.
pub(super) const BUDGETED_CALL_DEPTH: u32 = 200;

/// What a step budget counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BudgetUnit {
    /// One step per expression evaluated.
    Expressions,
    /// One step per function body entered and per pass of a loop.
    Rounds,
}

impl ExprFlow {
    fn into_value(self) -> Result<Value, Value> {
        match self {
            ExprFlow::Value(v) => Ok(v),
            ExprFlow::Propagate(v) => Err(v),
        }
    }
}

/// A `@budget` an agent runs inside, with what had been spent under it when
/// that agent began.
#[derive(Debug, Clone, Copy)]
struct EnclosingBudget {
    budget: Decimal,
    spent_before: Decimal,
}

/// What a streaming agent's body has spent and its caller has not yet
/// counted (native streamed prompts NS-6b-3): the body runs in the stream's
/// producer, after the call returned, and adds each spend here; the
/// interpreter that called the agent folds it into its own spend.
type StreamSpend = Arc<std::sync::Mutex<Decimal>>;

/// Money in the interpreter is exact (exact money EM-1): a budget and its
/// spend are `Decimal`, so ten thousand calls at $0.00045 are exactly
/// $4.50, and a budget of $0.10 stops at $0.10, not a float's neighbor.
type Decimal = corvid_decimal::Decimal;

/// `spent + cost`, exactly. A spend past what `Decimal` holds is an error,
/// never a wrap or a rounded total.
fn add_spend(spent: Decimal, cost: Decimal, span: Span) -> Result<Decimal, InterpError> {
    spent.checked_add(&cost).map_err(|error| {
        InterpError::new(InterpErrorKind::Other(format!("the run's spend is past an exact amount: {error}")), span)
    })
}

struct Interpreter<'ir> {
    ir: &'ir IrFile,
    env: Env,
    test_fallbacks: Option<Box<test_fallbacks::Fallbacks>>,
    /// The `caller:` line of the test this interpreter runs, set only on
    /// the test's own interpreter and those of its `parallel` arms, and
    /// never passed to the agents it calls: the calls it lists are the
    /// test's own.
    test_caller: Option<&'ir corvid_ir::IrTestCaller>,
    types_by_id: HashMap<DefId, &'ir IrType>,
    tools_by_id: HashMap<DefId, &'ir IrTool>,
    prompts_by_id: HashMap<DefId, &'ir IrPrompt>,
    agents_by_id: HashMap<DefId, &'ir IrAgent>,
    fixtures_by_id: HashMap<DefId, &'ir IrFixture>,
    /// Connector operations indexed by their lowered `IrTool` DefId
    /// (slice 52g-3c). A tool-call whose `def_id` is in this map is a
    /// connector operation: the VM dispatches it through the connector
    /// path (in the deployment-selected mode) instead of the generic
    /// tool registry. The value is the owning connector plus the
    /// operation's declarative HTTP/mock metadata.
    connector_ops_by_id: HashMap<DefId, (&'ir IrConnector, &'ir IrOperation)>,
    /// The call to the world outside most recently started, shared with
    /// the agents this one calls and the arms of its `parallel` blocks.
    /// When a `try ... timeout` expires, the call it was waiting on is
    /// this one, which its fallback reads as `failure.call`.
    waiting_on: Arc<std::sync::Mutex<Option<String>>>,
    mock_tools: HashMap<DefId, &'ir IrMock>,
    /// Circuit-breaker state (slice 50k): per-tool CONSECUTIVE
    /// failure counts, shared across sub-interpreters within a run.
    /// Run-scoped by design — wall-clock cooldowns would break
    /// replay determinism.
    breaker_state: Arc<std::sync::Mutex<HashMap<String, u64>>>,
    /// How many more expressions this evaluation may evaluate, shared
    /// with the agents and calcs it calls. `None`, as for every run of a
    /// program, is no limit. The compiler sets one when it evaluates a
    /// constant expression, so a calc that loops stops the evaluation
    /// and never the compiler (`constant_eval`).
    step_budget: Option<Arc<std::sync::atomic::AtomicU64>>,
    /// What one step of [`Self::step_budget`] is: an expression, for the
    /// compiler's evaluation of a constant, or a round, for a calc rule
    /// (one function body entered, or one pass of a loop), which native
    /// code counts the same way (`ffi_bridge::rule_budget`).
    budget_unit: BudgetUnit,
    /// How many calls deep this interpreter is. A budgeted evaluation
    /// stops at [`BUDGETED_CALL_DEPTH`], with the budget's own error, so a
    /// calc that recurses a hundred thousand deep ends long before its
    /// step budget would. A program stops at
    /// [`stack_room::NESTED_CALL_LIMIT`], with a sentence that says so.
    call_depth: u32,
    runtime: &'ir Runtime,
    local_names: HashMap<LocalId, String>,
    stepper: Option<StepController>,
    stream_sender: Option<StreamSender>,
    stream_locals: HashMap<LocalId, StreamChunk>,
    cost_budget: Option<Decimal>,
    cost_used: Decimal,
    /// The budgets this agent runs inside, outermost first: each enclosing
    /// `@budget` with what had been spent under it when this agent began.
    /// A budget covers its whole call tree, so every charge here is checked
    /// against each of them as well as against `cost_budget`.
    enclosing_budgets: Vec<EnclosingBudget>,
    stream_cost_budget: Option<Decimal>,
    stream_cost_used: Decimal,
    /// The spend counts of the streaming agents this agent called, folded
    /// into `cost_used` before each charge and when the body ends.
    opened_streams: Vec<StreamSpend>,
    /// When this interpreter runs a streaming agent's body: where it adds
    /// what it spends, for the agent's caller.
    stream_spend_sink: Option<StreamSpend>,
    /// This arm's view of its `parallel:` block or fan-out, when this
    /// interpreter runs one arm (slice 52d), shared with the sub-interpreters
    /// of the agents the arm calls. Asked at every tool dispatch: it stops
    /// an arm its group cancelled unless the arm is past a non-reversible
    /// step, and on replay stops a recorded-cancelled arm at its recorded
    /// call (`corvid_runtime::parallel_group`). `None` outside an arm.
    arm_gate: Option<Arc<corvid_runtime::parallel_group::ArmGate>>,
    /// The open `atomic:` block's transaction (B09 P7a), shared with
    /// the agents it calls so their table operations join it. `None`
    /// outside an `atomic:` block.
    table_transaction: Option<Arc<corvid_runtime::tables::TableTransaction>>,
    /// The written rows a live re-check reads instead of its whole query
    /// (live L2). Set only on the entry agent's interpreter, never passed
    /// to the agents it calls.
    written_keys: Option<Arc<tables::WrittenKeys>>,
    /// The refusal a page route's `return status 422 <page>` returned its
    /// page with, read with the result by whoever runs the request. It is
    /// this run's, never shared with another.
    page_status: Option<u16>,
}

impl<'ir> Interpreter<'ir> {
    fn new(ir: &'ir IrFile, runtime: &'ir Runtime) -> Self {
        // The GGUF models the program imports answer the prompts routed to
        // them, by the name each is imported as (B51 N3).
        for import in &ir.imports {
            if let (Some(alias), Some(corvid_models::LoadedModel::Language(file))) = (&import.alias, &import.model) {
                runtime.register_local_language_model(alias, file.clone(), import.declared_in.as_deref());
            }
            // An imported embedding model answers `embed` by its name
            // (embeddings E5).
            if let (Some(alias), Some(corvid_models::LoadedModel::Embedder(encoder))) = (&import.alias, &import.model) {
                runtime.register_local_embedding_model(alias, encoder.clone());
            }
        }
        // A model declared with its provider answers to its name, through
        // that provider, with the provider's id for it (embeddings E1), and
        // its declared price prices its calls (model prices MP-1).
        for declaration in corvid_runtime::model_declarations::model_declarations(ir) {
            runtime.register_model_declaration(&declaration);
        }
        // The Python functions the program imports, reached through
        // `call_tool` by their `python:` names, as a built program reaches
        // them. Installing them here covers every command that runs a
        // program, whatever runtime it built.
        if ir.tools.iter().any(|tool| tool.python.is_some()) {
            runtime.install_python_calls(corvid_runtime::python_calls::python_calls_from_ir(ir));
        }
        let types_by_id: HashMap<DefId, &IrType> = ir.types.iter().map(|t| (t.id, t)).collect();
        let tools_by_id: HashMap<DefId, &IrTool> = ir.tools.iter().map(|t| (t.id, t)).collect();
        let prompts_by_id: HashMap<DefId, &IrPrompt> =
            ir.prompts.iter().map(|p| (p.id, p)).collect();
        let agents_by_id: HashMap<DefId, &IrAgent> = ir.agents.iter().map(|a| (a.id, a)).collect();
        let fixtures_by_id: HashMap<DefId, &IrFixture> =
            ir.fixtures.iter().map(|f| (f.id, f)).collect();
        let connector_ops_by_id: HashMap<DefId, (&IrConnector, &IrOperation)> = ir
            .connectors
            .iter()
            .flat_map(|c| c.operations.iter().map(move |op| (op.tool_id, (c, op))))
            .collect();
        Self {
            ir,
            env: Env::new(),
            test_fallbacks: None,
            test_caller: None,
            types_by_id,
            tools_by_id,
            prompts_by_id,
            agents_by_id,
            fixtures_by_id,
            connector_ops_by_id,
            mock_tools: HashMap::new(),
            breaker_state: Arc::new(std::sync::Mutex::new(HashMap::new())),
            step_budget: None,
            budget_unit: BudgetUnit::Expressions,
            call_depth: 0,
            waiting_on: Arc::new(std::sync::Mutex::new(None)),
            runtime,
            local_names: HashMap::new(),
            stepper: None,
            stream_sender: None,
            stream_locals: HashMap::new(),
            cost_budget: None,
            cost_used: Decimal::ZERO,
            enclosing_budgets: Vec::new(),
            stream_cost_budget: None,
            stream_cost_used: Decimal::ZERO,
            opened_streams: Vec::new(),
            stream_spend_sink: None,
            // A watched run can be cancelled (cancel a run CR-1): its code
            // runs inside the run's gate, which every call asks.
            arm_gate: runtime.run_progress().map(|progress| progress.run_gate()),
            table_transaction: None,
            written_keys: None,
            page_status: None,
        }
    }

    fn with_mocks(mut self) -> Self {
        if !self.runtime.has_replay_source() {
            self.mock_tools = self.ir.mocks.iter().map(|m| (m.target_id, m)).collect();
        }
        self
    }

    fn check_grounded_argument(ir: &IrFile, param: &IrParam, value: &Value) -> Result<(), InterpError> {
        if matches!(param.ty, Type::Grounded(_)) && !matches!(value, Value::Grounded(_)) {
            return Err(InterpError::new(
                InterpErrorKind::TypeMismatch {
                    expected: ir.type_name(&param.ty),
                    got: value.type_name(),
                },
                param.span,
            ));
        }
        Ok(())
    }

    /// Stop a call whose argument breaks its parameter's refinement,
    /// before the callee runs: a tool's implementation never sees an
    /// out-of-range value. The rule is `conv::refinement_breach_of`.
    pub(crate) fn check_refined_arguments(
        callable: &str,
        params: &[IrParam],
        args: &[Value],
        span: Span,
    ) -> Result<(), InterpError> {
        for (param, value) in params.iter().zip(args) {
            let Some(refinement) = &param.refinement else { continue };
            if let Some(shown) = crate::conv::refinement_breach_of(refinement, value) {
                return Err(InterpError::new(
                    InterpErrorKind::ArgumentOutOfRange {
                        callable: callable.to_string(),
                        param: param.name.clone(),
                        rule: refinement.clone(),
                        measured: param.ty.rule_measures(),
                        value: shown,
                    },
                    span,
                ));
            }
        }
        Ok(())
    }

    fn bind_params(&mut self, agent: &'ir IrAgent, args: Vec<Value>) -> Result<(), InterpError> {
        if agent.params.len() != args.len() {
            return Err(InterpError::new(
                InterpErrorKind::DispatchFailed(format!(
                    "agent `{}` expects {} arg(s), got {}",
                    agent.name,
                    agent.params.len(),
                    args.len()
                )),
                agent.span,
            ));
        }
        Self::check_refined_arguments(&agent.name, &agent.params, &args, agent.span)?;
        for (p, v) in agent.params.iter().zip(args) {
            Self::check_grounded_argument(self.ir, p, &v)?;
            self.env.bind(p.local_id, v.clone());
            self.local_names.insert(p.local_id, p.name.clone());
            self.stream_locals.remove(&p.local_id);
        }
        Ok(())
    }

    async fn eval_mock_body(
        &mut self, mock: &'ir IrMock, name: &str, args: Vec<Value>, span: Span,
    ) -> Result<Value, InterpError> {
        let mut sub = Interpreter::new(self.ir, self.runtime);
        sub.mock_tools = self.mock_tools.clone();
        sub.step_budget = self.step_budget.clone();
        sub.budget_unit = self.budget_unit;
        sub.call_depth = self.call_depth + 1;
        sub.bind_ir_params(name, &mock.params, args, span)?;
        // A mock for a streaming prompt or tool yields its items, so its
        // body runs as a stream's producer, as a streaming agent's does,
        // inside every budget open at the call; what it spends is folded
        // into the caller as a streaming agent's spend is.
        if matches!(mock.return_ty, Type::Stream(_)) {
            sub.enclosing_budgets = self.budgets_for_callee();
            let stream = sub.spawn_stream_body(mock.body.clone(), None, mock.span)?;
            self.opened_streams.append(&mut sub.opened_streams);
            return Ok(stream);
        }
        match sub.eval_block(&mock.body).await? {
            Flow::Return(value) => Ok(value),
            Flow::Normal => Ok(Value::Nothing),
            Flow::Break | Flow::Continue => Err(InterpError::new(
                InterpErrorKind::Other("loop control flow escaped mock body".into()), mock.span)),
        }
    }

    fn bind_ir_params(
        &mut self,
        callable: &str,
        params: &'ir [IrParam],
        args: Vec<Value>,
        span: Span,
    ) -> Result<(), InterpError> {
        if params.len() != args.len() {
            return Err(InterpError::new(
                InterpErrorKind::DispatchFailed(format!(
                    "`{callable}` expects {} arg(s), got {}",
                    params.len(),
                    args.len()
                )),
                span,
            ));
        }
        for (p, v) in params.iter().zip(args) {
            self.env.bind(p.local_id, v.clone());
            self.local_names.insert(p.local_id, p.name.clone());
            self.stream_locals.remove(&p.local_id);
        }
        Ok(())
    }

    /// Dispatch a connector operation (slice 52g-3c) in the
    /// deployment-selected mode. The operation is an `IrTool`, so this
    /// runs inside the Tool arm's effect / approval / budget / taint /
    /// provenance / trace bracket — dispatch stays governed exactly like
    /// any tool call. Every invocation records a redacted
    /// `connector.invocation` evidence event (connector, operation,
    /// mode, effects, outcome — never the arguments or the payload).
    #[allow(clippy::too_many_arguments)]
    async fn dispatch_connector_operation(
        &self,
        connector: &'ir IrConnector,
        op: &'ir IrOperation,
        tool: &'ir IrTool,
        callee_name: &str,
        arg_values: Vec<Value>,
        result_decode_ty: &Type,
        span: Span,
    ) -> Result<Value, InterpError> {
        // The mode is chosen once at startup and validated by
        // `check_connector_startup`. Reaching dispatch with no mode is an
        // internal invariant violation — never a user-facing
        // `UnknownTool` (the operation resolved to a real tool; the
        // deployment simply failed to select a mode, which startup should
        // already have refused).
        let mode = self.runtime.connector_mode().ok_or_else(|| {
            InterpError::new(
                InterpErrorKind::DispatchFailed(format!(
                    "connector operation `{}.{}` reached dispatch with no selected mode — \
                     startup validation should have refused to start",
                    connector.name, op.name
                )),
                span,
            )
        })?;

        let outcome_result = match mode {
            ConnectorMode::Mock => {
                self.dispatch_connector_mock(connector, op, tool, callee_name, arg_values, span)
                    .await
            }
            // Real and Replay both go through the runtime's `call_tool`,
            // which routes by the runtime mode: in `replay` the recorded
            // interaction is served FIRST and a real request is never
            // made (strict no-real-fallback); in `real` the connector
            // branch performs the HTTP request. Recording (ToolCall /
            // ToolResult, credential-free) happens inside `call_tool`, so
            // a real run is directly replayable.
            ConnectorMode::Real | ConnectorMode::Replay => {
                // Slice 52h-2: an operation carrying a verified provider
                // protocol runs the DURABLE lifecycle (intent before
                // submit, provider job id bound only from a typed
                // response, every transition checkpointed) instead of a
                // one-shot request. It never treats the submit response
                // as completion.
                // The provider sees public JSON: an `Option` is its value
                // or `null`, as `T.to_json()` writes it.
                let payload_param = op.body.as_ref().and_then(|b| {
                    let file = tool.params.iter().any(|p| {
                        p.name == b.param_name && matches!(p.ty, Type::Bytes | Type::Upload(_))
                    });
                    (file || b.encoding == corvid_ast::BodyEncoding::Multipart).then_some(b.param_name.as_str())
                });
                let wire_args = connector_json::connector_arguments(
                    &tool.params,
                    &arg_values,
                    &self.types_by_id,
                    payload_param,
                )
                .map_err(|e| {
                    InterpError::new(
                        InterpErrorKind::Marshal(format!("connector `{callee_name}`: {e}")),
                        span,
                    )
                })?;
                if let (Some(_), Type::Stream(event_ty)) = (op.streams, result_decode_ty) {
                    return self
                        .open_connector_stream(callee_name, wire_args, event_ty, op.on_failure.as_deref(), tool.breaker.is_some(), span)
                        .await;
                }
                let revealed = wire_args.revealed();
                let wire_args = wire_args.recorded;
                if let Some(protocol) = &op.protocol {
                    match self
                        .runtime
                        .call_protocol_operation(callee_name, protocol, wire_args)
                        .await
                    {
                        Ok(result) => self.decode_connector_result(callee_name, None, result, result_decode_ty, span),
                        Err(e) => Err(InterpError::new(InterpErrorKind::Runtime(e), span)),
                    }
                } else {
                    self.dispatch_connector_via_runtime(
                        callee_name,
                        op.on_failure.as_deref(),
                        wire_args,
                        revealed,
                        result_decode_ty,
                        span,
                    )
                    .await
                }
            }
        };

        // Evidence (req 8): record connector / operation / mode /
        // effects / outcome — NEVER the arguments or the response
        // payload. Emitted as a host event, which replay classifies as
        // dispatch metadata and skips, so it never perturbs replay.
        self.runtime.record_connector_invocation(
            &connector.name,
            &op.name,
            mode,
            &tool.effect_names,
            outcome_result.is_ok(),
        );
        outcome_result
    }

    /// Mock-mode dispatch: evaluate the COMPILED `mock` expression with
    /// the operation's parameters bound to the typed call arguments. The
    /// real evaluator, real `Value`s — no JSON bypass. The startup check
    /// guarantees a mock payload exists when mock mode is selected, so
    /// its absence here is an internal invariant.
    async fn dispatch_connector_mock(
        &self,
        connector: &'ir IrConnector,
        op: &'ir IrOperation,
        tool: &'ir IrTool,
        callee_name: &str,
        arg_values: Vec<Value>,
        span: Span,
    ) -> Result<Value, InterpError> {
        let mock_expr = op.mock.as_ref().ok_or_else(|| {
            InterpError::new(
                InterpErrorKind::DispatchFailed(format!(
                    "connector `{}` operation `{}` selected mock mode but declares no mock \
                     payload — startup validation should have refused to start",
                    connector.name, op.name
                )),
                span,
            )
        })?;
        let mut sub = Interpreter::new(self.ir, self.runtime);
        sub.step_budget = self.step_budget.clone();
        sub.budget_unit = self.budget_unit;
        sub.call_depth = self.call_depth + 1;
        sub.bind_ir_params(callee_name, &tool.params, arg_values, span)?;
        match sub.eval_expr(mock_expr).await?.into_value() {
            Ok(value) => {
                // Slice 52h-2: a protocol-bearing operation's mock is
                // validated through the SAME transition engine the real
                // provider is judged by — its `status` must be a declared
                // status that transitions the initial state to a TERMINAL
                // one. A mock that could never terminate is a lie about
                // the protocol, so it fails here rather than at 3am.
                if let Some(protocol) = &op.protocol {
                    self.validate_protocol_mock(protocol, connector, op, &value, span)?;
                }
                Ok(connector_json::mock_response(value, &tool.return_ty))
            }
            Err(_propagated) => Err(InterpError::new(
                InterpErrorKind::Other(format!(
                    "connector `{}` operation `{}` mock payload propagated an error instead of \
                     producing a value",
                    connector.name, op.name
                )),
                span,
            )),
        }
    }

    /// Slice 52h-2: judge a protocol operation's `mock:` payload with the
    /// same engine the real provider faces. The mock stands in for the
    /// provider's terminal observation, so its `status` must be declared
    /// and must transition the initial state to a terminal state.
    fn validate_protocol_mock(
        &self,
        protocol: &corvid_ast::ProviderProtocolDecl,
        connector: &'ir IrConnector,
        op: &'ir IrOperation,
        value: &Value,
        span: Span,
    ) -> Result<(), InterpError> {
        use corvid_runtime::protocol::{is_terminal, observe, ProtocolIntentState};
        let json = value_to_json(value);
        let payload = if json.get("tag").and_then(|t| t.as_str()) == Some("ok") {
            json.get("ok").cloned().unwrap_or(json.clone())
        } else {
            json.clone()
        };
        let mut intent = ProtocolIntentState::new(protocol);
        observe(protocol, &op.name, &mut intent, &payload).map_err(|e| {
            InterpError::new(
                InterpErrorKind::DispatchFailed(format!(
                    "connector `{}`: {}",
                    connector.name,
                    e.message()
                )),
                span,
            )
        })?;
        if !is_terminal(protocol, &intent.state) {
            return Err(InterpError::new(
                InterpErrorKind::DispatchFailed(format!(
                    "connector `{}` operation `{}`: the `mock:` payload's status `{}` leaves the \
                     protocol in non-terminal state `{}` — a mock stands in for the provider's \
                     FINAL observation, so it must reach a terminal state",
                    connector.name,
                    op.name,
                    intent.status_history.last().cloned().unwrap_or_default(),
                    intent.state
                )),
                span,
            ));
        }
        Ok(())
    }

    /// Real/replay dispatch: route the operation through the runtime's
    /// `call_tool`, which records the interaction (real) or serves it
    /// from the recorded trace (replay, never real), then decode the
    /// JSON response to the operation's return type. The credential is
    /// resolved and attached inside `call_tool`'s connector branch — it
    /// never reaches the VM or the recorded args/result.
    async fn dispatch_connector_via_runtime(
        &self,
        callee_name: &str,
        on_failure: Option<&str>,
        wire_args: Vec<serde_json::Value>,
        revealed: Option<corvid_runtime::RevealedToolArguments>,
        result_decode_ty: &Type,
        span: Span,
    ) -> Result<Value, InterpError> {
        // A file body is recorded by digest and sent by its bytes.
        let result = match revealed {
            Some(revealed) => self.runtime.call_tool_revealing_secrets(callee_name, wire_args, revealed).await,
            None => self.runtime.call_tool(callee_name, wire_args).await,
        };
        let result = result
            .map_err(|e| InterpError::new(InterpErrorKind::Runtime(e), span))?;
        self.decode_connector_result(callee_name, on_failure, result, result_decode_ty, span)
    }

    /// A streamed connector call: open the runtime's event stream and
    /// decode each event into `T` as it arrives, through the public JSON
    /// mapping. Dropping the returned stream aborts the producer, which
    /// drops the HTTP response and closes the upstream connection.
    /// With `on failure` over `Result` events (decision 7), an event that
    /// does not decode becomes the stream's final `Err` event, as the
    /// runtime makes an outage one. With a circuit breaker, a stream that
    /// ends with an `Err` event counts as one consecutive failure and a
    /// stream that ends cleanly resets the count, the rule a request
    /// follows.
    async fn open_connector_stream(
        &self,
        callee_name: &str,
        wire_args: connector_json::ConnectorArguments,
        event_ty: &Type,
        on_failure: Option<&str>,
        counts_for_breaker: bool,
        span: Span,
    ) -> Result<Value, InterpError> {
        let events = self
            .runtime
            .call_connector_stream(callee_name, wire_args.recorded, wire_args.implementation)
            .await
            .map_err(|e| InterpError::new(InterpErrorKind::Runtime(e), span))?;
        let (sender, stream) = crate::value::StreamValue::channel(effect_compose::default_stream_backpressure());
        let types: std::sync::Arc<Vec<IrType>> = std::sync::Arc::new(self.ir.types.clone());
        let event_ty = event_ty.clone();
        let name = callee_name.to_string();
        let on_failure = on_failure.map(str::to_string);
        let breaker = counts_for_breaker.then(|| self.breaker_state.clone());
        stream.spawn_producer(async move {
            let types_by_id: HashMap<DefId, &IrType> = types.iter().map(|t| (t.id, t)).collect();
            let mut events = events;
            let mut ended_in_failure = false;
            while let Some(item) = futures::StreamExt::next(&mut events).await {
                let next = match item {
                    Ok(json) => match connector_json::connector_result(json, &event_ty, &types_by_id) {
                        Ok(value) => Ok(value),
                        Err(problem) => match &on_failure {
                            Some(variant) => connector_json::failure_value(variant, &problem, &event_ty, &types_by_id)
                                .map_err(|e| InterpError::new(InterpErrorKind::Marshal(format!("connector `{name}`: {e}")), span)),
                            None => Err(InterpError::new(InterpErrorKind::UnusableReply(corvid_public_json::unusable_answer("connector", &name, &problem)), span)),
                        },
                    },
                    Err(e) => Err(InterpError::new(InterpErrorKind::Runtime(e), span)),
                };
                // An `Err` event ends the stream: the runtime yields an
                // outage last, and an undecodable event ends it here.
                let final_err = matches!(next, Ok(Value::ResultErr(_)));
                ended_in_failure = final_err || next.is_err();
                let stop = next.is_err() || (on_failure.is_some() && final_err);
                if !sender.send(next).await || stop {
                    break;
                }
            }
            if let Some(state) = breaker {
                let mut state = state.lock().expect("breaker state poisoned");
                let count = state.entry(name.clone()).or_insert(0);
                if ended_in_failure {
                    *count += 1;
                } else {
                    *count = 0;
                }
            }
        });
        Ok(Value::Stream(stream))
    }

    /// Read a connector result through the public JSON mapping; a
    /// response that does not match the declared type names the path.
    fn decode_connector_result(
        &self,
        callee_name: &str,
        on_failure: Option<&str>,
        result: serde_json::Value,
        result_decode_ty: &Type,
        span: Span,
    ) -> Result<Value, InterpError> {
        match connector_json::connector_result(result, result_decode_ty, &self.types_by_id) {
            Ok(value) => Ok(value),
            // A response that does not match the declared type is a
            // failure too: with `on failure`, the typed error says why.
            Err(problem) => match on_failure {
                Some(variant) => connector_json::failure_value(variant, &problem, result_decode_ty, &self.types_by_id)
                    .map_err(|e| InterpError::new(InterpErrorKind::Marshal(format!("connector `{callee_name}`: {e}")), span)),
                None => Err(InterpError::new(
                    InterpErrorKind::UnusableReply(corvid_public_json::unusable_answer("connector", callee_name, &problem)),
                    span,
                )),
            },
        }
    }

    /// A `match` arm is done, or its guard failed: the names its pattern
    /// bound end with it.
    fn end_arm_names(&mut self, names: &[corvid_resolve::LocalId]) {
        for name in names {
            self.env.unbind(*name);
            self.local_names.remove(name);
        }
    }

    fn env_snapshot(&self) -> step::EnvSnapshot {
        step::snapshot_env(&self.env, &self.local_names)
    }

    async fn maybe_yield(&mut self, event: StepEvent) -> Result<StepAction, InterpError> {
        if let Some(stepper) = self.stepper.as_mut() {
            let action = stepper.yield_event(event).await;
            if matches!(action, StepAction::Abort) {
                return Err(InterpError::new(
                    InterpErrorKind::Other("execution aborted by step controller".into()),
                    Span::new(0, 0),
                ));
            }
            Ok(action)
        } else {
            Ok(StepAction::Resume)
        }
    }

    fn should_yield_statement(&self) -> bool {
        self.stepper
            .as_ref()
            .is_some_and(|s| s.should_yield_on_statement())
    }

    fn should_yield_boundary(&self) -> bool {
        self.stepper
            .as_ref()
            .is_some_and(|s| s.should_yield_on_boundary())
    }

    /// Spend one step of the step budget, if there is one, or stop with
    /// [`InterpErrorKind::StepLimit`] when none is left.
    fn spend_step(&self, span: Span) -> Result<(), InterpError> {
        if let Some(budget) = &self.step_budget {
            use std::sync::atomic::Ordering;
            if budget.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |left| left.checked_sub(1)).is_err() {
                return Err(InterpError::new(InterpErrorKind::StepLimit, span));
            }
        }
        Ok(())
    }

    /// Spend one round, where the budget counts rounds: a function body
    /// entered or a pass of a loop.
    pub(super) fn spend_round(&self, span: Span) -> Result<(), InterpError> {
        if self.budget_unit == BudgetUnit::Rounds {
            self.spend_step(span)?;
        }
        Ok(())
    }

    // NOTE: `expr` is NOT tied to the `'ir` file lifetime — closure
    // bodies (slice 45j) live inside `Value::Closure` cells and are
    // evaluated through this same entry point.
    fn eval_expr<'a>(
        &'a mut self,
        expr: &'a IrExpr,
    ) -> futures::future::BoxFuture<'a, Result<ExprFlow, InterpError>> {
        // An evaluation with a step budget spends one step here, and stops
        // when none is left. A run of a program has no budget.
        if self.budget_unit == BudgetUnit::Expressions {
            if let Err(error) = self.spend_step(expr.span) {
                return Box::pin(async move { Err(error) });
            }
        }
        // Poll only the selected expression's future at each recursion level.
        boxed_arms! { &expr.kind =>
            // Builtin methods (slice 45c) — one arm per
            // `BuiltinMethodKind`; the shared corvid_types table
            // guarantees the checker only let matching receivers
            // through.
            IrExprKind::BuiltinMethod {
                kind,
                receiver,
                args,
            } => {
                let recv = match self.eval_expr(receiver).await?.into_value() {
                    Ok(v) => v,
                    Err(v) => return Ok(ExprFlow::Propagate(v)),
                };
                // `value.confidence()` reads what rides on the value, so
                // it is answered before the receiver is read as its type.
                if matches!(kind, corvid_types::BuiltinMethodKind::Confidence) {
                    return Ok(ExprFlow::Value(Value::Float(value_confidence(&recv))));
                }
                let mut arg_vals = Vec::with_capacity(args.len());
                for a in args {
                    match self.eval_expr(a).await?.into_value() {
                        Ok(v) => arg_vals.push(v),
                        Err(v) => return Ok(ExprFlow::Propagate(v)),
                    }
                }
                // Grounded methods GM-1: a call the checker typed as
                // grounded runs on the plain values, and its result is
                // grounded by the receiver's and the arguments' sources.
                let mut grounded_by: Option<(crate::ProvenanceChain, f64)> = None;
                // Confidence on values CV-3: the least confidence carried
                // with no source (no retrieval in its chain) by the receiver and the arguments. A
                // call typed plain gives a result that unsure, as an
                // operator on them does. A method call once dropped it,
                // so `classify(x).to_upper()` passed a confidence gate
                // that `classify(x)` did not.
                let mut unsure_by = 1.0_f64;
                for value in std::iter::once(&recv).chain(arg_vals.iter()) {
                    if let Value::Grounded(carried) = value {
                        if !carried.provenance.has_retrieval() {
                            unsure_by = unsure_by.min(carried.confidence);
                        }
                    }
                }
                let (recv, arg_vals) = if matches!(expr.ty, Type::Grounded(_)) {
                    let mut plain = |value: Value| match value {
                        grounded @ Value::Grounded(_) => {
                            let (inner, chain, confidence) = expr::unwrap_for_op(grounded);
                            match &mut grounded_by {
                                Some((sources, least)) => {
                                    sources.merge(&chain);
                                    *least = least.min(confidence);
                                }
                                None => grounded_by = Some((chain, confidence)),
                            }
                            inner
                        }
                        other => other,
                    };
                    let recv = plain(recv);
                    (recv, arg_vals.into_iter().map(&mut plain).collect::<Vec<_>>())
                } else {
                    // A call the checker typed plain runs on its operands
                    // as their types say: an operand whose type is plain
                    // is the value itself, even when it carries a
                    // confidence. One typed grounded is left as it is
                    // (`doc.to_json()` writes its sources).
                    let typed = |value: Value, ty: &Type| {
                        if matches!(ty.untainted(), Type::Grounded(_)) { value } else { value.ungrounded().into_owned() }
                    };
                    let recv = typed(recv, &receiver.ty);
                    let arg_vals = arg_vals.into_iter().zip(args.iter()).map(|(value, arg)| typed(value, &arg.ty)).collect::<Vec<_>>();
                    (recv, arg_vals)
                };
                let called: Result<ExprFlow, InterpError> = async {
                // The lambda-taking methods (slice 45j) re-enter
                // the evaluator to apply the closure, so they
                // dispatch here in the async path instead of the
                // sync helper.
                {
                    use corvid_types::BuiltinMethodKind as Bmk;
                    // A list drawn one row at a time: a row whose drawing
                    // stops is given Corvid's mark in its place.
                    if *kind == Bmk::ListShowEach {
                        let calc = match args.first().map(|arg| &arg.kind) {
                            Some(IrExprKind::Decl { name, .. }) => name.clone(),
                            _ => "the row's calc".to_string(),
                        };
                        return self.eval_show_each(recv, arg_vals, &expr.ty, &calc, expr.span).await.map(ExprFlow::Value);
                    }
                    if matches!(
                        kind,
                        Bmk::ListMap
                            | Bmk::ListFilter
                            | Bmk::ListFold
                            | Bmk::ListAny
                            | Bmk::ListAll
                            | Bmk::ResultMapErr
                    ) {
                        return self
                            .eval_higher_order_list_method(*kind, recv, arg_vals, expr.span)
                            .await
                            .map(ExprFlow::Value);
                    }
                    // `Person.name.check(value)`: the field's rule, held as
                    // building a record holds it, with a refusal for an
                    // answer in place of a stop.
                    if *kind == Bmk::RuleCheck {
                        return self.eval_rule_check(recv, args, expr.span).await.map(ExprFlow::Value);
                    }
                    // `T.from_json(text)` (B01): the target type is the
                    // `T` of the call's checked `Result<T, JsonError>`.
                    if matches!(kind, Bmk::JsonDecode | Bmk::JsonDecodeStrict) {
                        return eval_json_decode(*kind, &recv, &expr.ty, &self.types_by_id, expr.span)
                            .map(ExprFlow::Value);
                    }
                    // `value.to_json()` (B01) walks the receiver's
                    // checked type, as native code must.
                    if matches!(kind, Bmk::JsonEncode) {
                        return eval_json_encode(&recv, &receiver.ty, &self.types_by_id, expr.span)
                            .map(ExprFlow::Value);
                    }
                    // Argon2id spends tens of milliseconds of CPU at the
                    // hash's own cost. It runs on the blocking pool, so the
                    // thread this program shares with other requests keeps
                    // serving them while one password is checked.
                    if let (Bmk::SecretVerifyPassword, Value::Secret(secret), Some(Value::String(hash))) =
                        (kind, &recv, arg_vals.first())
                    {
                        let (secret, hash) = (secret.clone(), hash.clone());
                        let verified = tokio::task::spawn_blocking(move || secret.verify_password(&hash))
                            .await
                            .map_err(|err| {
                                InterpError::new(
                                    InterpErrorKind::Other(format!("internal: the password check stopped: {err}")),
                                    expr.span,
                                )
                            })?;
                        return Ok(ExprFlow::Value(Value::Bool(verified)));
                    }
                    // `by.token("github")` (user credentials C2) reads the
                    // person's kept token from the runtime, which records
                    // the read (presence only) so a replay takes the same
                    // branch.
                    if matches!(kind, Bmk::CallerToken) {
                        let actor = match &recv {
                            Value::Struct(caller) => caller.get_field("id"),
                            _ => None,
                        };
                        let (Some(Value::String(actor)), Some(Value::String(provider))) = (actor, arg_vals.first()) else {
                            return Err(InterpError::new(
                                InterpErrorKind::Other("internal: `token` needs a caller and a provider name".into()),
                                expr.span,
                            ));
                        };
                        let token = self
                            .runtime
                            .caller_token(&actor, provider)
                            .await
                            .map_err(|e| InterpError::new(InterpErrorKind::Runtime(e), expr.span))?;
                        return Ok(ExprFlow::Value(match token {
                            Some(secret) => Value::OptionSome(crate::value::BoxedValue::new(Value::Secret(secret))),
                            None => Value::OptionNone,
                        }));
                    }
                }
                // B06 — a replay warns when this operation's zone rules
                // may differ from the recording's tz database.
                if let Some((operation, zone)) = time::zone_rules_use(*kind, &recv, &arg_vals) {
                    self.runtime.note_zone_rules_use(operation, &zone);
                }
                Ok(ExprFlow::Value(eval_builtin_method(
                    *kind, recv, arg_vals, expr.span, &self.types_by_id,
                )?))
                }
                .await;
                match (called?, grounded_by) {
                    (ExprFlow::Value(Value::Grounded(mut already)), Some((sources, least))) => {
                        already.provenance.merge(&sources);
                        already.confidence = already.confidence.min(least);
                        Ok(ExprFlow::Value(Value::Grounded(already)))
                    }
                    (ExprFlow::Value(value), Some((sources, least))) => Ok(ExprFlow::Value(Value::Grounded(
                        crate::value::GroundedValue::with_confidence(value, sources, least),
                    ))),
                    // `Nothing`, a function and a stream are not values a
                    // confidence rides on, as in the checker's rule.
                    (ExprFlow::Value(value), None)
                        if unsure_by < 1.0
                            && !matches!(value, Value::Nothing | Value::Closure(_) | Value::Stream(_) | Value::Grounded(_)) =>
                    {
                        Ok(ExprFlow::Value(effect_compose::with_value_confidence(value, unsure_by)))
                    }
                    (flow, _) => Ok(flow),
                }
            },
            IrExprKind::Literal(lit) => Ok(ExprFlow::Value(eval_literal(lit))),

            // Named struct literal (slice 45n): build the cell from
            // the spread's fields first (handle copies into a NEW
            // cell), then apply the named overrides.
            IrExprKind::StructLiteral {
                def_id,
                type_name,
                fields,
                spread,
            } => {
                let mut out: Vec<(String, Value)> = Vec::new();
                if let Some(s) = spread {
                    let base = match self.eval_expr(s).await?.into_value() {
                        Ok(v) => v,
                        Err(v) => return Ok(ExprFlow::Propagate(v)),
                    };
                    match base {
                        Value::Struct(sv) => {
                            sv.with_fields(|m| {
                                for (k, v) in m {
                                    out.push((k.clone(), v.clone()));
                                }
                            });
                        }
                        other => {
                            return Err(InterpError::new(
                                InterpErrorKind::TypeMismatch {
                                    expected: type_name.clone(),
                                    got: other.type_name(),
                                },
                                expr.span,
                            ));
                        }
                    }
                }
                for (fname, fexpr) in fields {
                    let v = match self.eval_expr(fexpr).await?.into_value() {
                        Ok(v) => v,
                        Err(v) => return Ok(ExprFlow::Propagate(v)),
                    };
                    if let Some(slot) = out.iter_mut().find(|(k, _)| k == fname) {
                        slot.1 = v;
                    } else {
                        out.push((fname.clone(), v));
                    }
                }
                // A field read from the spread already holds its refinement,
                // so only the fields the source names are checked, in the
                // order the record holds them, as native code checks them.
                if let Some(record) = self.types_by_id.get(def_id).copied() {
                    for (name, value) in out.iter().filter(|(name, _)| fields.iter().any(|(named, _)| named == name)) {
                        if let Some(field) = record.fields.iter().find(|f| f.name == *name) {
                            self.hold_field(type_name, field, value, expr.span).await?;
                        }
                    }
                }
                Ok(ExprFlow::Value(Value::new_struct(
                    *def_id,
                    type_name.clone(),
                    out,
                )))
            },
            // Lambda (slice 45j): evaluate to a closure that
            // snapshots the visible environment BY VALUE. Values
            // clone; heap cells share.
            IrExprKind::Lambda { params, body, source_hash } => {
                Ok(ExprFlow::Value(Value::Closure(ClosureValue::new(
                    params
                        .iter()
                        .map(|p| (p.local_id, p.name.clone()))
                        .collect(),
                    (**body).clone(),
                    self.env.entries_snapshot(),
                    source_hash.clone(),
                ))))
            },

            IrExprKind::Local { local_id, .. } => self
                .env
                .lookup(*local_id)
                .map(ExprFlow::Value)
                .ok_or_else(|| {
                    InterpError::new(InterpErrorKind::UndefinedLocal(*local_id), expr.span)
                }),

            IrExprKind::Decl { def_id, .. } if self.agents_by_id.get(def_id).is_some_and(|f| f.pure_fn) => {
                let f = self.agents_by_id[def_id];
                // A declaration has no lexical captures. Forward through the
                // ordinary call path so returns and typed errors keep their semantics.
                let args = f.params.iter().map(|p| IrExpr {
                    kind: IrExprKind::Local { local_id: p.local_id, name: p.name.clone() },
                    ty: p.ty.clone(),
                    span: p.span,
                }).collect();
                let call = IrExpr {
                    kind: IrExprKind::Call {
                        kind: IrCallKind::Agent { def_id: *def_id },
                        callee_name: f.name.clone(),
                        args,
                    },
                    ty: f.return_ty.clone(),
                    span: expr.span,
                };
                let params = f.params.iter().map(|p| (p.local_id, p.name.clone())).collect();
                Ok(ExprFlow::Value(Value::Closure(ClosureValue::forwarding(params, call, f.source_hash.clone()))))
            },
            IrExprKind::Decl { .. } => Err(InterpError::new(
                InterpErrorKind::NotImplemented(
                    "bare top-level declaration reference (imports/functions)".into(),
                ),
                expr.span,
            )),

            IrExprKind::Call {
                kind,
                callee_name,
                args,
            } => {
                self.eval_call(kind, callee_name, args, &expr.ty, expr.span)
                    .await
            },

            IrExprKind::Ask { prompt, target_ty } => {
                let prompt = match self.eval_expr(prompt).await?.into_value() {
                    Ok(Value::String(s)) => s.to_string(),
                    Ok(other) => {
                        return Err(InterpError::new(
                            InterpErrorKind::TypeMismatch {
                                expected: "String".into(),
                                got: other.type_name(),
                            },
                            prompt.span,
                        ));
                    }
                    Err(v) => return Ok(ExprFlow::Propagate(v)),
                };
                let value = self
                    .runtime
                    .ask_human(&prompt, self.ir.type_name(target_ty))
                    .await
                    .map_err(|err| InterpError::new(InterpErrorKind::Runtime(err), expr.span))?;
                let value = json_to_value(value, target_ty, &self.types_by_id).map_err(|err| {
                    InterpError::new(
                        InterpErrorKind::Runtime(corvid_runtime::RuntimeError::Marshal(
                            err.to_string(),
                        )),
                        expr.span,
                    )
                })?;
                Ok(ExprFlow::Value(value))
            },

            IrExprKind::Choose { options } => {
                let options_value = match self.eval_expr(options).await?.into_value() {
                    Ok(v) => v,
                    Err(v) => return Ok(ExprFlow::Propagate(v)),
                };
                let Value::List(list) = options_value else {
                    return Err(InterpError::new(
                        InterpErrorKind::TypeMismatch {
                            expected: "List".into(),
                            got: options_value.type_name(),
                        },
                        options.span,
                    ));
                };
                let values = list.iter_cloned();
                let options_json = values.iter().map(value_to_json).collect::<Vec<_>>();
                let index = self
                    .runtime
                    .choose_human(options_json)
                    .await
                    .map_err(|err| InterpError::new(InterpErrorKind::Runtime(err), expr.span))?;
                let Some(value) = values.get(index).cloned() else {
                    return Err(InterpError::new(
                        InterpErrorKind::Runtime(corvid_runtime::RuntimeError::Other(format!(
                            "human choice index {index} out of range"
                        ))),
                        expr.span,
                    ));
                };
                Ok(ExprFlow::Value(value))
            },

            IrExprKind::FieldAccess { target, field } => {
                let t = match self.eval_expr(target).await?.into_value() {
                    Ok(v) => v,
                    Err(v) => return Ok(ExprFlow::Propagate(v)),
                };
                read_field(t, field, expr.span).map(ExprFlow::Value)
            },

            IrExprKind::UnwrapGrounded { value: inner } => {
                // Confidence on values CV-3c: around a value whose type is
                // plain this is where an `Uncertain<T>` is read as its
                // `T`, and the confidence ends. A value carrying a source
                // is not one of those, and is unwrapped as before.
                let ends_confidence = !matches!(inner.ty.untainted(), Type::Grounded(_));
                let value = match self.eval_expr(inner).await?.into_value() {
                    Ok(v) => v,
                    Err(v) => return Ok(ExprFlow::Propagate(v)),
                };
                if ends_confidence {
                    if let Value::Grounded(carried) = &value {
                        if !carried.provenance.has_retrieval() {
                            return Ok(ExprFlow::Value(carried.inner.get()));
                        }
                    }
                }
                match value {
                    Value::Grounded(grounded) => {
                        // Slice 7b semantics: discard the
                        // provenance chain (the typechecker-flagged
                        // legacy coercion is the user explicitly
                        // dropping "where it came from"), but
                        // preserve confidence — "how trusty it is"
                        // is a separate concern that downstream
                        // confidence-gate checks still need. The
                        // re-wrap keeps `Value::Grounded` only when
                        // confidence < 1.0 so a fully-confident
                        // value strips clean to bare.
                        let conf = grounded.confidence;
                        let inner = grounded.inner.get();
                        if conf < 1.0 {
                            Ok(ExprFlow::Value(Value::Grounded(
                                crate::value::GroundedValue::with_confidence(
                                    inner,
                                    crate::ProvenanceChain::new(),
                                    conf,
                                ),
                            )))
                        } else {
                            Ok(ExprFlow::Value(inner))
                        }
                    }
                    // Defensive no-op: the typechecker only inserts
                    // `UnwrapGrounded` where it observed a
                    // `Grounded<T> -> T` coercion, so the runtime
                    // should always deliver `Value::Grounded` here
                    // (`maybe_ground_*_result` aligns the runtime
                    // with the type promise). If a tier ships out of
                    // sync, the strip is a harmless identity rather
                    // than a panic.
                    other => Ok(ExprFlow::Value(other)),
                }
            },

            IrExprKind::Index { target, index } => {
                let t = match self.eval_expr(target).await?.into_value() {
                    Ok(v) => v,
                    Err(v) => return Ok(ExprFlow::Propagate(v)),
                };
                let i = match self.eval_expr(index).await?.into_value() {
                    Ok(v) => v,
                    Err(v) => return Ok(ExprFlow::Propagate(v)),
                };
                // An index reads into a grounded list or map as into the
                // value inside it, and what it reads is given the sources,
                // unless it is grounded already.
                let (t, grounding) = match t {
                    Value::Grounded(grounded) => (grounded.inner.get(), Some((grounded.provenance.clone(), grounded.confidence))),
                    plain => (plain, None),
                };
                // A grounded index or key chose what is read: the read
                // carries its sources after the list's, at the lesser
                // confidence.
                let (i, grounding) = match i {
                    Value::Grounded(chose) => {
                        let grounding = match grounding {
                            Some((mut provenance, confidence)) => {
                                provenance.merge(&chose.provenance);
                                (provenance, confidence.min(chose.confidence))
                            }
                            None => (chose.provenance.clone(), chose.confidence),
                        };
                        (chose.inner.get(), Some(grounding))
                    }
                    plain => (plain, grounding),
                };
                let ground = |read: Value| match (&grounding, read) {
                    (Some(_), read @ Value::Grounded(_)) | (None, read) => read,
                    (Some((provenance, confidence)), read) => {
                        Value::Grounded(crate::value::GroundedValue::with_confidence(read, provenance.clone(), *confidence))
                    }
                };
                match (t, i) {
                    // Map read (45g): m[k] returns Option<V> — a
                    // missing key is None, never a trap.
                    (Value::Map(m), key) => Ok(ExprFlow::Value(ground(match m.get_by_key(&key) {
                        Some(v) => Value::OptionSome(crate::value::BoxedValue::new(v)),
                        None => Value::OptionNone,
                    }))),
                    (Value::List(items), Value::Int(idx)) => {
                        let len = items.len();
                        let in_range = idx >= 0 && (idx as usize) < len;
                        if !in_range {
                            return Err(InterpError::new(
                                InterpErrorKind::IndexOutOfBounds { len, index: idx },
                                expr.span,
                            ));
                        }
                        Ok(ExprFlow::Value(ground(
                            items.get(idx as usize).expect("checked list index"),
                        )))
                    }
                    (other, _) => Err(InterpError::new(
                        InterpErrorKind::TypeMismatch {
                            expected: "List".into(),
                            got: other.type_name(),
                        },
                        expr.span,
                    )),
                }
            },

            IrExprKind::BinOp { op, left, right } => {
                if matches!(op, BinaryOp::And | BinaryOp::Or) {
                    return self.eval_boolean_chain(*op, left, right).await;
                }
                let l = match self.eval_expr(left).await?.into_value() {
                    Ok(v) => v,
                    Err(v) => return Ok(ExprFlow::Propagate(v)),
                };
                let r = match self.eval_expr(right).await?.into_value() {
                    Ok(v) => v,
                    Err(v) => return Ok(ExprFlow::Propagate(v)),
                };
                Ok(ExprFlow::Value(eval_binop(*op, l, r, expr.span, false)?))
            },

            IrExprKind::WrappingBinOp { op, left, right } => {
                let l = match self.eval_expr(left).await?.into_value() {
                    Ok(v) => v,
                    Err(v) => return Ok(ExprFlow::Propagate(v)),
                };
                let r = match self.eval_expr(right).await?.into_value() {
                    Ok(v) => v,
                    Err(v) => return Ok(ExprFlow::Propagate(v)),
                };
                Ok(ExprFlow::Value(eval_binop(*op, l, r, expr.span, true)?))
            },

            IrExprKind::UnOp { op, operand } => {
                let v = match self.eval_expr(operand).await?.into_value() {
                    Ok(v) => v,
                    Err(v) => return Ok(ExprFlow::Propagate(v)),
                };
                Ok(ExprFlow::Value(eval_unop(*op, v, expr.span, false)?))
            },

            IrExprKind::WrappingUnOp { op, operand } => {
                let v = match self.eval_expr(operand).await?.into_value() {
                    Ok(v) => v,
                    Err(v) => return Ok(ExprFlow::Propagate(v)),
                };
                Ok(ExprFlow::Value(eval_unop(*op, v, expr.span, true)?))
            },

            // `match`: evaluate the scrutinee once, then try each arm in
            // order. The names a pattern binds are its arm's own (the
            // resolver gives each arm locals nothing else reads), so they
            // are bound for the guard and the result and gone after:
            // a later lambda does not capture them, and the values they
            // held are not kept alive. The checker's exhaustiveness pass
            // makes the no-arm trap unreachable except through guards.
            IrExprKind::Match { scrutinee, arms } => {
                let value = match self.eval_expr(scrutinee).await?.into_value() {
                    Ok(v) => v,
                    Err(v) => return Ok(ExprFlow::Propagate(v)),
                };
                for arm in arms {
                    let mut bindings: Vec<(corvid_resolve::LocalId, String, Value)> = Vec::new();
                    if !pattern_matches(&arm.pattern, &value, &mut bindings) {
                        continue;
                    }
                    let arm_names: Vec<corvid_resolve::LocalId> = bindings.iter().map(|(local_id, ..)| *local_id).collect();
                    for (local_id, name, v) in bindings {
                        self.env.bind(local_id, v);
                        self.local_names.insert(local_id, name);
                    }
                    if let Some(guard) = &arm.guard {
                        let g = match self.eval_expr(guard).await?.into_value() {
                            Ok(v) => v,
                            Err(v) => return Ok(ExprFlow::Propagate(v)),
                        };
                        match g {
                            Value::Bool(true) => {}
                            Value::Bool(false) => {
                                self.end_arm_names(&arm_names);
                                continue;
                            }
                            other => {
                                return Err(InterpError::new(
                                    InterpErrorKind::TypeMismatch {
                                        expected: "Bool".into(),
                                        got: other.type_name(),
                                    },
                                    guard.span,
                                ))
                            }
                        }
                    }
                    let result = self.eval_expr(&arm.body).await;
                    self.end_arm_names(&arm_names);
                    return result;
                }
                Err(InterpError::new(
                    InterpErrorKind::DispatchFailed(
                        "no match arm matched the scrutinee (guards excluded every arm)"
                            .to_string(),
                    ),
                    expr.span,
                ))
            },
            IrExprKind::MapLiteral { keys, values } => {
                let mut entries = Vec::with_capacity(keys.len());
                for (k, v) in keys.iter().zip(values) {
                    let kv = match self.eval_expr(k).await?.into_value() {
                        Ok(x) => x,
                        Err(x) => return Ok(ExprFlow::Propagate(x)),
                    };
                    let vv = match self.eval_expr(v).await?.into_value() {
                        Ok(x) => x,
                        Err(x) => return Ok(ExprFlow::Propagate(x)),
                    };
                    entries.push((kv, vv));
                }
                // MapValue::new applies last-duplicate-wins.
                Ok(ExprFlow::Value(Value::Map(crate::value::MapValue::new(
                    entries,
                ))))
            },
            // Dynamic fan-out (B46): the body for every item, at most
            // `limit` at a time, through the runner `parallel:` uses; the
            // results in the input's order.
            IrExprKind::ParallelFor { var_local, var_name, iterable, limit, body } => {
                let items = match self.eval_expr(iterable).await?.into_value() {
                    Ok(Value::List(list)) => list.iter_cloned(),
                    Ok(other) => {
                        return Err(InterpError::new(
                            InterpErrorKind::TypeMismatch { expected: "List".into(), got: other.type_name() },
                            iterable.span,
                        ))
                    }
                    Err(v) => return Ok(ExprFlow::Propagate(v)),
                };
                let at_most = match self.eval_expr(limit).await?.into_value() {
                    Ok(Value::Int(n)) if (1..=corvid_types::FAN_OUT_MAX_LIMIT).contains(&n) => n as usize,
                    Ok(Value::Int(n)) => return Err(InterpError::new(InterpErrorKind::FanOutLimit { limit: n }, limit.span)),
                    Ok(other) => {
                        return Err(InterpError::new(
                            InterpErrorKind::TypeMismatch { expected: "Int".into(), got: other.type_name() },
                            limit.span,
                        ))
                    }
                    Err(v) => return Ok(ExprFlow::Propagate(v)),
                };
                // Under a budget, the whole fan-out's worst case must fit
                // what is left before any item starts. The checker already
                // holds a budgeted agent to its fan-out's most items; this is
                // the run-time half, as `charge_cost` is for spending, so no
                // item starts that the money left could not finish.
                if let Some(remaining) = self.budget_left() {
                    let per_item = crate::parallel_profile::arm_effect_profile(self.ir, body).cost;
                    let count = i64::try_from(items.len()).unwrap_or(i64::MAX);
                    // Exact, so a fan-out that fits to the cent is let through
                    // without a tolerance, and one a cent over is not.
                    let worst = per_item.checked_mul(&Decimal::from_int(count));
                    if worst.map_or(true, |worst| worst > remaining) {
                        return Err(InterpError::new(
                            InterpErrorKind::FanOutOverBudget { items: items.len(), per_item: per_item.to_float(), remaining: remaining.to_float() },
                            expr.span,
                        ));
                    }
                }
                let arms = items
                    .into_iter()
                    .enumerate()
                    .map(|(i, item)| {
                        let mut env = self.env.clone();
                        env.bind(*var_local, item);
                        parallel_arms::Arm { name: format!("{var_name}[{i}]"), expr: body, env }
                    })
                    .collect();
                let outcomes = self.run_arms(corvid_runtime::parallel_group::GroupForm::FanOut { var: var_name }, arms, Some(at_most), expr.span).await?;
                // The first real failure, in input order, is the fan-out's; a
                // cancelled item is the scheduler's sentinel, never the result.
                let mut values = Vec::with_capacity(outcomes.len());
                let mut failure = None;
                for outcome in outcomes {
                    match outcome {
                        Ok(flow) => match flow.into_value() {
                            Ok(v) => values.push(v),
                            Err(v) => return Ok(ExprFlow::Propagate(v)),
                        },
                        Err(e) if e.kind.is_stop() => {}
                        Err(e) => {
                            failure.get_or_insert(e);
                        }
                    }
                }
                if let Some(e) = failure {
                    return Err(e);
                }
                Ok(ExprFlow::Value(Value::List(ListValue::new(values))))
            },

            IrExprKind::List { items } => {
                let mut out = Vec::with_capacity(items.len());
                for it in items {
                    match self.eval_expr(it).await?.into_value() {
                        Ok(v) => out.push(v),
                        Err(v) => return Ok(ExprFlow::Propagate(v)),
                    }
                }
                Ok(ExprFlow::Value(Value::List(ListValue::new(out))))
            },

            IrExprKind::WeakNew { strong } => {
                let strong = match self.eval_expr(strong).await?.into_value() {
                    Ok(v) => v,
                    Err(v) => return Ok(ExprFlow::Propagate(v)),
                };
                let weak = strong.downgrade().ok_or_else(|| {
                    InterpError::new(
                        InterpErrorKind::TypeMismatch {
                            expected: "String, Struct, or List".into(),
                            got: strong.type_name(),
                        },
                        expr.span,
                    )
                })?;
                Ok(ExprFlow::Value(Value::Weak(weak)))
            },

            IrExprKind::WeakUpgrade { weak } => {
                let weak = match self.eval_expr(weak).await?.into_value() {
                    Ok(v) => v,
                    Err(v) => return Ok(ExprFlow::Propagate(v)),
                };
                match weak {
                    Value::Weak(weak) => match weak.upgrade() {
                        Some(value) => {
                            Ok(ExprFlow::Value(Value::OptionSome(BoxedValue::new(value))))
                        }
                        None => Ok(ExprFlow::Value(Value::OptionNone)),
                    },
                    other => Err(InterpError::new(
                        InterpErrorKind::TypeMismatch {
                            expected: "Weak".into(),
                            got: other.type_name(),
                        },
                        expr.span,
                    )),
                }
            },

            IrExprKind::StreamSplitBy { stream, key } => {
                let stream = match self.eval_expr(stream).await?.into_value() {
                    Ok(v) => v,
                    Err(v) => return Ok(ExprFlow::Propagate(v)),
                };
                stream_ops::split_by(stream, key, expr.span)
                    .await
                    .map(ExprFlow::Value)
            },

            IrExprKind::StreamMerge { groups, policy } => {
                let groups = match self.eval_expr(groups).await?.into_value() {
                    Ok(v) => v,
                    Err(v) => return Ok(ExprFlow::Propagate(v)),
                };
                stream_ops::merge(groups, *policy, expr.span)
                    .await
                    .map(ExprFlow::Value)
            },

            IrExprKind::StreamOrderedBy { stream, policy } => {
                let stream = match self.eval_expr(stream).await?.into_value() {
                    Ok(v) => v,
                    Err(v) => return Ok(ExprFlow::Propagate(v)),
                };
                stream_ops::ordered_by(stream, *policy, expr.span)
                    .await
                    .map(ExprFlow::Value)
            },

            IrExprKind::StreamResumeToken { stream } => {
                let stream = match self.eval_expr(stream).await?.into_value() {
                    Ok(v) => v,
                    Err(v) => return Ok(ExprFlow::Propagate(v)),
                };
                match stream {
                    Value::Stream(stream) => match stream.resume_token() {
                        Some(token) => Ok(ExprFlow::Value(Value::ResumeToken(token))),
                        None => Err(InterpError::new(
                            InterpErrorKind::Other(
                                "stream does not carry a resumable prompt context".into(),
                            ),
                            expr.span,
                        )),
                    },
                    other => Err(InterpError::new(
                        InterpErrorKind::TypeMismatch {
                            expected: "Stream<T>".into(),
                            got: other.type_name(),
                        },
                        expr.span,
                    )),
                }
            },

            IrExprKind::ResumeStream {
                prompt_def_id,
                prompt_name,
                token,
            } => {
                let token = match self.eval_expr(token).await?.into_value() {
                    Ok(v) => v,
                    Err(v) => return Ok(ExprFlow::Propagate(v)),
                };
                match token {
                    Value::ResumeToken(token) => {
                        self.resume_prompt_stream(*prompt_def_id, prompt_name, token, expr.span)
                            .await
                    }
                    other => Err(InterpError::new(
                        InterpErrorKind::TypeMismatch {
                            expected: "ResumeToken<T>".into(),
                            got: other.type_name(),
                        },
                        expr.span,
                    )),
                }
            },

            IrExprKind::ResultOk { inner } => {
                let v = match self.eval_expr(inner).await?.into_value() {
                    Ok(v) => v,
                    Err(v) => return Ok(ExprFlow::Propagate(v)),
                };
                Ok(ExprFlow::Value(Value::ResultOk(BoxedValue::new(v))))
            },

            IrExprKind::ResultErr { inner } => {
                let v = match self.eval_expr(inner).await?.into_value() {
                    Ok(v) => v,
                    Err(v) => return Ok(ExprFlow::Propagate(v)),
                };
                Ok(ExprFlow::Value(Value::ResultErr(BoxedValue::new(v))))
            },

            IrExprKind::OptionSome { inner } => {
                let v = match self.eval_expr(inner).await?.into_value() {
                    Ok(v) => v,
                    Err(v) => return Ok(ExprFlow::Propagate(v)),
                };
                Ok(ExprFlow::Value(Value::OptionSome(BoxedValue::new(v))))
            },

            IrExprKind::OptionNone => Ok(ExprFlow::Value(Value::OptionNone)),

            IrExprKind::PageNew { items, next_cursor } => {
                let items_v = match self.eval_expr(items).await?.into_value() {
                    Ok(v) => v,
                    Err(v) => return Ok(ExprFlow::Propagate(v)),
                };
                let cursor_v = match self.eval_expr(next_cursor).await?.into_value() {
                    Ok(v) => v,
                    Err(v) => return Ok(ExprFlow::Propagate(v)),
                };
                // `has_more` is derived from `next_cursor`'s presence — a
                // `Some(_)` cursor means another page exists. The cursor
                // is unwrapped from the `Option` so the JSON envelope
                // carries `next_cursor: "<cursor>"` or `null`, not the
                // tagged option form (slice 52c-2).
                let (has_more, next_cursor_field) = match cursor_v {
                    Value::OptionSome(v) => (true, v.get()),
                    Value::OptionNone => (false, Value::Nothing),
                    other => (false, other),
                };
                let page = crate::value::StructValue::new(
                    DefId(0),
                    "Page",
                    // Field names come from Type::page_fields, the
                    // envelope's one definition.
                    corvid_types::Type::page_fields(&corvid_types::Type::Unknown)
                        .into_iter()
                        .map(|(name, _)| name.to_string())
                        .zip([items_v, next_cursor_field, Value::Bool(has_more)])
                        .collect::<Vec<_>>(),
                );
                Ok(ExprFlow::Value(Value::Struct(page)))
            },

            IrExprKind::TableOp { op, table, args } => {
                let mut values = Vec::with_capacity(args.len());
                for arg in args {
                    match self.eval_expr(arg).await?.into_value() {
                        Ok(v) => values.push(v),
                        Err(v) => return Ok(ExprFlow::Propagate(v)),
                    }
                }
                self.eval_table_op(*op, table, values, expr.span).await.map(ExprFlow::Value)
            },

            IrExprKind::TableQuery { table, filter, order, descending, take, aggregate, nearest } => {
                let mut operands = Vec::new();
                for operand in corvid_ir::table_query_operands(filter, nearest, take) {
                    match self.eval_expr(operand).await?.into_value() {
                        Ok(v) => operands.push(v),
                        Err(v) => return Ok(ExprFlow::Propagate(v)),
                    }
                }
                match aggregate {
                    Some(aggregate) => self.eval_table_aggregate(table, filter.as_ref(), aggregate, operands, &expr.ty, expr.span).await,
                    None => {
                        let ranked_by = nearest.as_ref().map(|nearest| nearest.column.as_str());
                        self.eval_table_query(table, filter.as_ref(), order.as_deref(), *descending, ranked_by, operands, expr.span).await
                    }
                }
                .map(ExprFlow::Value)
            },

            IrExprKind::TryPropagate { inner } => {
                let inner = match self.eval_expr(inner).await? {
                    ExprFlow::Value(v) => v,
                    ExprFlow::Propagate(v) => return Ok(ExprFlow::Propagate(v)),
                };
                match inner {
                    Value::ResultOk(v) => Ok(ExprFlow::Value(v.get())),
                    Value::ResultErr(v) => Ok(ExprFlow::Propagate(Value::ResultErr(v))),
                    Value::OptionSome(v) => Ok(ExprFlow::Value(v.get())),
                    Value::OptionNone => Ok(ExprFlow::Propagate(Value::OptionNone)),
                    other => Err(InterpError::new(
                        InterpErrorKind::TypeMismatch {
                            expected: "Result or Option".into(),
                            got: other.type_name(),
                        },
                        expr.span,
                    )),
                }
            },

            // trusted(expr) is a compile-time assertion; at runtime
            // it is the identity.
            IrExprKind::TrustBoundary { inner } => self.eval_expr(inner).await,

            // Built only by native lowering, after the front end.
            IrExprKind::Outage(_) => Err(InterpError::new(
                InterpErrorKind::Other("internal error: native outage unwinding reached the interpreter".into()),
                expr.span,
            )),
            IrExprKind::TryRetry {
                body,
                attempts,
                backoff: _,
                timeout_ms,
                fallback,
                failure,
            } => {
                if let Some(check) = &mut self.test_fallbacks {
                    check.begin_try();
                }
                let total = (*attempts).max(1);
                let timeout_ms = *timeout_ms;
                let mut last_runtime_error: Option<InterpError> = None;
                let mut last_result_err: Option<Value> = None;
                let mut last_stream_start_err: Option<InterpError> = None;
                let mut last_stream_start_chunk: Option<StreamChunk> = None;
                let mut saw_option_retry = false;
                for _ in 0..total {
                    *self.waiting_on.lock().expect("waiting-on marker poisoned") = None;
                    // Per-attempt wall-clock bound (slice 50k):
                    // expiry counts as a retryable error, so
                    // `timeout` + `retry` compose naturally.
                    let start_attempt = async {
                        let value = self.eval_expr(body).await?;
                        let first = match &value {
                            ExprFlow::Value(Value::Stream(stream)) => stream.next_chunk().await,
                            _ => None,
                        };
                        Ok((value, first))
                    };
                    let attempt = match timeout_ms {
                        Some(ms) => match tokio::time::timeout(std::time::Duration::from_millis(ms), start_attempt).await {
                            Ok(attempt) => attempt,
                            // The call the attempt was waiting on is the
                            // one that took too long.
                            Err(_) => {
                                let mut expired = InterpError::new(InterpErrorKind::Timeout { milliseconds: ms }, body.span);
                                expired.call = self.waiting_on.lock().expect("waiting-on marker poisoned").clone();
                                Err(expired)
                            }
                        },
                        None => start_attempt.await,
                    };
                    match attempt {
                        Ok((ExprFlow::Value(Value::Stream(stream)), first)) => {
                            match first {
                                Some(Ok(chunk)) if stream_start_is_retryable(&chunk.value) => {
                                    if matches!(chunk.value, Value::OptionNone) {
                                        saw_option_retry = true;
                                    } else {
                                        last_stream_start_chunk = Some(chunk);
                                    }
                                }
                                Some(Ok(chunk)) => {
                                    let combined = self.prepend_stream_chunk(chunk, stream);
                                    return Ok(ExprFlow::Value(combined));
                                }
                                Some(Err(err)) => {
                                    last_stream_start_err = Some(err);
                                }
                                None => return Ok(ExprFlow::Value(Value::Stream(stream))),
                            }
                        }
                        Ok((ExprFlow::Value(Value::ResultErr(err)), _)) => {
                            last_result_err = Some(Value::ResultErr(err));
                        }
                        Ok((ExprFlow::Value(Value::OptionNone), _)) => {
                            saw_option_retry = true;
                        }
                        Ok((ExprFlow::Value(v), _)) => return Ok(ExprFlow::Value(v)),
                        Ok((ExprFlow::Propagate(v), _)) => return Ok(ExprFlow::Propagate(v)),
                        // Only an outage is worth another attempt: a bug
                        // fails the same way again, and a denied approval
                        // or an exceeded budget is a decision to respect.
                        Err(err) if !err.is_outage() => return Err(err),
                        Err(err) => last_runtime_error = Some(err),
                    }
                }
                if let Some(v) = last_result_err {
                    Ok(ExprFlow::Value(v))
                } else if let Some(chunk) = last_stream_start_chunk {
                    Ok(ExprFlow::Value(
                        self.singleton_stream(chunk, default_stream_backpressure())
                            .await?,
                    ))
                } else if saw_option_retry {
                    Ok(ExprFlow::Value(Value::OptionNone))
                } else if let Some(err) = last_stream_start_err {
                    Ok(ExprFlow::Value(
                        self.singleton_stream_error(err, default_stream_backpressure())
                            .await?,
                    ))
                } else if let Some(err) = last_runtime_error {
                    // Only an outage reaches here (anything else was
                    // raised at once), so `else` answers it. A replay
                    // serves the recorded outage, so it takes the same
                    // fallback.
                    match fallback {
                        Some(fallback) => {
                            // What the recorded answers have to say of
                            // this failure: no answer for the question,
                            // or an answer the prompt's type refused.
                            let said = match &err.kind {
                                InterpErrorKind::Runtime(corvid_runtime::RuntimeError::NoRecordedAnswer { message, .. }) => Some(message.as_str()),
                                _ => err.said_by_fallback.as_deref(),
                            };
                            // The notice says itself when its last copy
                            // goes: at once here, or, in a test, unless
                            // the test checks the answer.
                            let notice = said.map(test_fallbacks::Notice::new).filter(|_| self.test_fallbacks.is_some());
                            if let Some(local) = failure {
                                let caught = self.failure_value(&err);
                                self.env.bind(*local, caught);
                            }
                            let answer = self.eval_expr(fallback).await;
                            if let (Some(check), Some(notice)) = (&mut self.test_fallbacks, notice) {
                                check.answered(expr.span, notice);
                            }
                            answer
                        }
                        None => Err(err),
                    }
                } else {
                    Ok(ExprFlow::Value(Value::Nothing))
                }
            },

            IrExprKind::Replay {
                trace,
                arms,
                else_body,
            } => {
                self.eval_replay_expr(trace, arms, else_body, expr.span)
                    .await
            },
        }
    }

    /// Apply a closure (slice 45j): install its captured
    /// environment, bind parameters, evaluate the body, restore the
    /// caller's environment (also on error). `?` propagation inside
    /// a lambda body is rejected loudly — the closure boundary is
    /// not a Result-returning function.
    #[async_recursion]
    async fn apply_closure(
        &mut self,
        closure: &ClosureValue,
        args: Vec<Value>,
        span: Span,
    ) -> Result<Value, InterpError> {
        if args.len() != closure.arity() {
            return Err(InterpError::new(
                InterpErrorKind::DispatchFailed(format!(
                    "closure expects {}, got {}",
                    corvid_ast::counted(closure.arity(), "argument"),
                    args.len()
                )),
                span,
            ));
        }
        // A lambda's body is a round, as a lifted lambda's is in native
        // code. A named function used as a value is counted once, when
        // the function's own body is entered.
        if !closure.forwards() {
            self.spend_round(span)?;
        }
        out_of_time::between_steps(self.runtime, span).await?;
        let mut call_env = Env::new();
        for (lid, v) in closure.env_cloned() {
            call_env.bind(lid, v);
        }
        for ((lid, _), v) in closure.params().iter().zip(args) {
            call_env.bind(*lid, v);
        }
        let saved = std::mem::replace(&mut self.env, call_env);
        let result = self.eval_expr(closure.body()).await;
        self.env = saved;
        match result?.into_value() {
            Ok(v) => Ok(v),
            Err(_) => Err(InterpError::new(
                InterpErrorKind::NotImplemented(
                    "`?` propagation inside a lambda body (return the Result and branch at the call site instead)"
                        .into(),
                ),
                span,
            )),
        }
    }

    /// The lambda-taking `List` methods (slice 45j): `map`,
    /// `filter`, `fold`, `any`, `all`. Applies the closure once per
    /// element, left to right; `any`/`all` short-circuit.
    async fn eval_higher_order_list_method(
        &mut self,
        kind: corvid_types::BuiltinMethodKind,
        recv: Value,
        mut args: Vec<Value>,
        span: Span,
    ) -> Result<Value, InterpError> {
        use corvid_types::BuiltinMethodKind as Bmk;
        // Result.map_err (45l): the one lambda-taking method whose
        // receiver is not a list. Ok passes through untouched; the
        // closure runs only on the Err side.
        if kind == Bmk::ResultMapErr {
            let f = match args.remove(0) {
                Value::Closure(c) => c,
                other => {
                    return Err(InterpError::new(
                        InterpErrorKind::TypeMismatch {
                            expected: "Function".into(),
                            got: other.type_name(),
                        },
                        span,
                    ))
                }
            };
            return match recv {
                Value::ResultOk(v) => Ok(Value::ResultOk(v)),
                Value::ResultErr(e) => {
                    let mapped = self.apply_closure(&f, vec![e.get()], span).await?;
                    Ok(Value::ResultErr(BoxedValue::new(mapped)))
                }
                other => Err(InterpError::new(
                    InterpErrorKind::TypeMismatch {
                        expected: "Result".into(),
                        got: other.type_name(),
                    },
                    span,
                )),
            };
        }
        let Value::List(list) = &recv else {
            return Err(InterpError::new(
                InterpErrorKind::TypeMismatch {
                    expected: "List".into(),
                    got: recv.type_name(),
                },
                span,
            ));
        };
        let items = list.iter_cloned();
        let want_closure = |v: Value, span: Span| -> Result<ClosureValue, InterpError> {
            match v {
                Value::Closure(c) => Ok(c),
                other => Err(InterpError::new(
                    InterpErrorKind::TypeMismatch {
                        expected: "Function".into(),
                        got: other.type_name(),
                    },
                    span,
                )),
            }
        };
        match kind {
            Bmk::ListMap => {
                let f = want_closure(args.remove(0), span)?;
                let mut out = Vec::with_capacity(items.len());
                for item in items {
                    out.push(self.apply_closure(&f, vec![item], span).await?);
                }
                Ok(Value::List(ListValue::new(out)))
            }
            Bmk::ListFilter => {
                let f = want_closure(args.remove(0), span)?;
                let mut out = Vec::new();
                for item in items {
                    match self.apply_closure(&f, vec![item.clone()], span).await? {
                        Value::Bool(true) => out.push(item),
                        Value::Bool(false) => {}
                        other => {
                            return Err(InterpError::new(
                                InterpErrorKind::TypeMismatch {
                                    expected: "Bool (from the filter predicate)".into(),
                                    got: other.type_name(),
                                },
                                span,
                            ));
                        }
                    }
                }
                Ok(Value::List(ListValue::new(out)))
            }
            Bmk::ListFold => {
                let mut acc = args.remove(0);
                let f = want_closure(args.remove(0), span)?;
                for item in items {
                    acc = self.apply_closure(&f, vec![acc, item], span).await?;
                }
                Ok(acc)
            }
            Bmk::ListAny | Bmk::ListAll => {
                let f = want_closure(args.remove(0), span)?;
                let is_all = kind == Bmk::ListAll;
                for item in items {
                    match self.apply_closure(&f, vec![item], span).await? {
                        Value::Bool(b) => {
                            if b != is_all {
                                // any: first true wins; all: first
                                // false loses. Short-circuit.
                                return Ok(Value::Bool(!is_all));
                            }
                        }
                        other => {
                            return Err(InterpError::new(
                                InterpErrorKind::TypeMismatch {
                                    expected: "Bool (from the predicate)".into(),
                                    got: other.type_name(),
                                },
                                span,
                            ));
                        }
                    }
                }
                Ok(Value::Bool(is_all))
            }
            other => Err(InterpError::new(
                InterpErrorKind::DispatchFailed(format!(
                    "{other:?} is not a higher-order list method"
                )),
                span,
            )),
        }
    }

    async fn eval_boolean_chain(
        &mut self,
        op: BinaryOp,
        left: &IrExpr,
        right: &IrExpr,
    ) -> Result<ExprFlow, InterpError> {
        let (stop_value, left_context, right_context) = match op {
            BinaryOp::And => (false, "left operand of `and`", "right operand of `and`"),
            BinaryOp::Or => (true, "left operand of `or`", "right operand of `or`"),
            _ => unreachable!("expected a short-circuit operator"),
        };
        // Visit leaves left to right. The parser's left-associated chains can
        // contain many operands even in a single flat source expression.
        let mut pending = vec![(right, right_context), (left, left_context)];
        while let Some((operand, context)) = pending.pop() {
            if let IrExprKind::BinOp { op: nested, left, right } = &operand.kind {
                if *nested == op {
                    pending.push((right, right_context));
                    pending.push((left, left_context));
                    continue;
                }
            }
            let value = match self.eval_expr(operand).await?.into_value() {
                Ok(value) => value,
                Err(value) => return Ok(ExprFlow::Propagate(value)),
            };
            if require_bool(&value, operand.span, context)? == stop_value {
                return Ok(ExprFlow::Value(Value::Bool(stop_value)));
            }
        }
        Ok(ExprFlow::Value(Value::Bool(!stop_value)))
    }

    /// Dispatch a call expression. Routes Tool / Prompt / Agent through
    /// the right runtime path; an `Unknown` kind is a hard error
    /// (typecheck should have caught it).
    // Keep the tool-dispatch future out of each nested expression evaluator.
    #[async_recursion]
    async fn eval_call(
        &mut self,
        kind: &IrCallKind,
        callee_name: &str,
        args: &[IrExpr],
        result_ty: &Type,
        span: Span,
    ) -> Result<ExprFlow, InterpError> {
        // Evaluate args eagerly (left to right) before any external call.
        let mut arg_values = Vec::with_capacity(args.len());
        // In a test: the fallback's answer among a calc's arguments. One
        // is kept; a second fallback's notice is still said.
        let mut fallback_answer = None;
        let computes_only = matches!(kind, IrCallKind::Agent { def_id } if self.agents_by_id.get(def_id).is_some_and(|agent| agent.pure_fn));
        for a in args {
            match self.eval_expr(a).await?.into_value() {
                Ok(v) => arg_values.push(v),
                Err(v) => return Ok(ExprFlow::Propagate(v)),
            }
            if computes_only && fallback_answer.is_none() {
                fallback_answer = self.test_fallbacks.as_ref().and_then(|check| check.answer(a));
            }
        }

        // A call to the world outside: while it runs, it is the call an
        // expiring `try ... timeout` was waiting on, and an outage it
        // returns names it as `failure.call`.
        let outside = calls_outside(kind);
        if outside {
            *self.waiting_on.lock().expect("waiting-on marker poisoned") = Some(callee_name.to_string());
        }
        let runtime = self.runtime;
        let call = self.dispatch_evaluated_call(kind, callee_name, arg_values, result_ty, span);
        let mut result = if outside { out_of_time::before_the_limit(runtime, span, call).await } else { call.await };
        if let Err(error) = &mut result {
            if outside && error.call.is_none() && error.is_outage() {
                error.call = Some(callee_name.to_string());
            }
        }
        if let (Ok(ExprFlow::Value(_)), Some(check), Some(notice)) = (&result, &mut self.test_fallbacks, fallback_answer) {
            check.computed_from(span, notice);
        }
        result
    }

    /// Dispatch a call whose arguments [`Self::eval_call`] evaluated.
    fn dispatch_evaluated_call<'a>(
        &'a mut self,
        kind: &'a IrCallKind,
        callee_name: &'a str,
        arg_values: Vec<Value>,
        result_ty: &'a Type,
        span: Span,
    ) -> futures::future::BoxFuture<'a, Result<ExprFlow, InterpError>> {
        boxed_arms! { kind =>
            IrCallKind::Tool { def_id, .. } => {
                let tool = self.tools_by_id.get(def_id).copied().ok_or_else(|| {
                    InterpError::new(
                        InterpErrorKind::DispatchFailed(format!(
                            "tool `{callee_name}` is missing from the IR"
                        )),
                        span,
                    )
                })?;
                Self::check_refined_arguments(&tool.name, &tool.params, &arg_values, span)?;

                // An arm of a `parallel:` block or fan-out asks its gate
                // before every tool call (slice 52d): replay stops a
                // recorded-cancelled arm at its recorded call, and live, an
                // arm its group cancelled stops before this next effect
                // unless it is already past a non-reversible step, which
                // then runs to completion.
                if let Some(gate) = &self.arm_gate {
                    if gate.before_dispatch(tool.effect_reversible).is_err() {
                        return Err(self.gate_stop(span));
                    }
                }

                // Circuit breaker (slice 50k): after N consecutive
                // failures this tool refuses fast with an error
                // naming the breaker, until a success resets it.
                if let Some(threshold) = tool.breaker {
                    let open = self
                        .breaker_state
                        .lock()
                        .expect("breaker state poisoned")
                        .get(callee_name)
                        .is_some_and(|count| *count >= threshold);
                    // An open breaker means the dependency is known to be
                    // down: an outage, like a timeout. A connector
                    // operation with `on failure` answers with its typed
                    // error, the reason naming the breaker.
                    let on_failure = self
                        .connector_ops_by_id
                        .get(def_id)
                        .and_then(|(_, op)| op.on_failure.as_deref());
                    if let (true, Some(variant)) = (open, on_failure) {
                        let reason = format!(
                            "circuit breaker open for `{callee_name}` after {threshold} consecutive failures; not called again this run"
                        );
                        let value = connector_json::failure_value(variant, &reason, &tool.return_ty, &self.types_by_id)
                            .map_err(|e| InterpError::new(InterpErrorKind::Marshal(format!("connector `{callee_name}`: {e}")), span))?;
                        return Ok(ExprFlow::Value(value));
                    }
                    if open {
                        return Err(InterpError::new(
                            InterpErrorKind::Other(format!(
                                "circuit breaker open for `{callee_name}`: {threshold}                                  consecutive failures — refusing further calls this run                                  (a success resets the breaker)"
                            )),
                            span,
                        ));
                    }
                }

                // The arguments in the public form, by declared type, a
                // `Secret` as `<redacted>`: what the trace records, an
                // approver is shown, and a tool without secrets receives.
                let json_args = tool_json::tool_arguments(
                    &tool, &arg_values, &self.types_by_id, crate::public_json::SecretArgument::Recorded,
                )
                .map_err(|problem| InterpError::new(InterpErrorKind::Marshal(problem), span))?;

                if tool.python_approval_required && !self.env.consume_python_approval(callee_name, &json_args) {
                    return Err(InterpError::new(
                        InterpErrorKind::Runtime(corvid_runtime::RuntimeError::ApprovalDenied {
                            action: callee_name.into(),
                        }), span,
                    ));
                }

                // Runtime confidence gate: if the tool has
                // `trust: autonomous_if_confident(T)` in its declared
                // effects, check that composed input confidence >= T.
                // If below, activate the same approval path used by
                // explicit `approve` statements before dispatching the
                // tool.
                let input_confidence = composed_confidence(&arg_values);
                let confidence_gate = tool.confidence_gate.map(|threshold| ConfidenceGateStep {
                    threshold,
                    actual: input_confidence,
                    triggered: input_confidence < threshold,
                });
                if let Some(gate) = confidence_gate {
                    if gate.triggered {
                        let label = corvid_types::config::confidence_gate_approval_label(callee_name);
                        if self.should_yield_boundary() {
                            let action = self
                                .maybe_yield(StepEvent::BeforeApproval {
                                    label: label.clone(),
                                    args: json_args.clone(),
                                    confidence_gate: Some(gate),
                                    span,
                                    env: self.env_snapshot(),
                                })
                                .await?;
                            match action {
                                StepAction::Approve => {
                                    self.maybe_yield(StepEvent::AfterApproval {
                                        label,
                                        approved: true,
                                        span,
                                    })
                                    .await?;
                                }
                                StepAction::Deny => {
                                    self.maybe_yield(StepEvent::AfterApproval {
                                        label: label.clone(),
                                        approved: false,
                                        span,
                                    })
                                    .await?;
                                    return Err(InterpError::new(
                                        InterpErrorKind::Runtime(
                                            corvid_runtime::RuntimeError::ApprovalDenied {
                                                action: label,
                                            },
                                        ),
                                        span,
                                    ));
                                }
                                _ => {
                                    let result =
                                        self.runtime.approval_gate(&label, json_args.clone()).await;
                                    let approved = result.is_ok();
                                    self.maybe_yield(StepEvent::AfterApproval {
                                        label,
                                        approved,
                                        span,
                                    })
                                    .await?;
                                    result.map_err(|e| {
                                        InterpError::new(InterpErrorKind::Runtime(e), span)
                                    })?;
                                }
                            }
                        } else {
                            self.runtime
                                .approval_gate(&label, json_args.clone())
                                .await
                                .map_err(|e| InterpError::new(InterpErrorKind::Runtime(e), span))?;
                        }
                    }
                }
                let is_grounded = tool_has_retrieval_effect(tool);
                // A grounded tool whose result holds `Grounded` inside, as
                // `List<Grounded<String>>` does, is read in its plain shape,
                // then each item is grounded (provenance through collections).
                let plain_result = (is_grounded && grounding::holds_grounded_below_top(&tool.return_ty))
                    .then(|| grounding::plain_shape(&tool.return_ty));
                let result_decode_ty = match (&plain_result, &tool.return_ty, is_grounded) {
                    (Some(plain), _, _) => match plain {
                        Type::Grounded(inner) => inner.as_ref(),
                        other => other,
                    },
                    (None, Type::Grounded(inner), true) => inner.as_ref(),
                    _ => &tool.return_ty,
                };

                if self.should_yield_boundary() {
                    let action = self
                        .maybe_yield(StepEvent::BeforeToolCall {
                            tool_name: callee_name.to_string(),
                            args: json_args.clone(),
                            input_confidence,
                            confidence_gate,
                            span,
                            env: self.env_snapshot(),
                        })
                        .await?;
                    if let StepAction::Override(val) = action {
                        let value = tool_json::tool_result(val, result_decode_ty, &self.types_by_id)
                            .map_err(|e| {
                                InterpError::new(
                                    InterpErrorKind::Marshal(format!(
                                        "tool `{callee_name}` override: {e}"
                                    )),
                                    span,
                                )
                            })?;
                        return Ok(ExprFlow::Value(maybe_ground_tool_result(
                            tool,
                            callee_name,
                            value,
                            &self.types_by_id,
                        )));
                    }
                }

                let start = std::time::Instant::now();
                // Kept to scrub a secret the tool echoes out of the step
                // event below; the program's value is never scrubbed.
                let mut echo_scrub: Option<corvid_runtime::RevealedToolArguments> = None;
                let result_value = if let Some(mock) = self.mock_tools.get(def_id).copied() {
                    // Before anything that would do the work: a test that
                    // mocks a connector's operation sends nothing.
                    self.eval_mock_body(mock, callee_name, arg_values, span).await?
                } else if let Some((connector, op)) =
                    self.connector_ops_by_id.get(def_id).copied()
                {
                    // Slice 52g-3c: a connector operation. Dispatch it in
                    // the deployment-selected mode. This sits inside the
                    // Tool arm, so the effect / approval / budget / taint
                    // / provenance / trace pipeline still brackets it —
                    // the operation IS a tool.
                    let outcome = self
                        .dispatch_connector_operation(
                            connector,
                            op,
                            tool,
                            callee_name,
                            arg_values,
                            result_decode_ty,
                            span,
                        )
                        .await;
                    // Circuit-breaker accounting for a connector, by the
                    // rule other tools follow: an error, or an `Err`
                    // result (a mapped status or an `on failure`
                    // variant), counts as one consecutive failure.
                    // A stream counts when it ends, in its producer
                    // (`open_connector_stream`), not when it opens.
                    if tool.breaker.is_some() && !matches!(&outcome, Ok(Value::Stream(_))) {
                        let failed = matches!(&outcome, Err(_) | Ok(Value::ResultErr(_)));
                        let mut state = self.breaker_state.lock().expect("breaker state poisoned");
                        let count = state.entry(callee_name.to_string()).or_insert(0);
                        if failed {
                            *count += 1;
                        } else {
                            *count = 0;
                        }
                    }
                    outcome?
                } else if is_stdlib_db_tool(callee_name) {
                    // Phase 33S3b — typed-Value dispatch for the
                    // executing SQLite stdlib tools. `db_open`
                    // returns `Value::DbHandle(Arc<...>)` directly
                    // (JSON cannot carry the opaque handle);
                    // `db_query` / `db_execute` extract the
                    // `Arc<DbHandleInner>` from the first arg's
                    // `Value::DbHandle` and pass it to the runtime
                    // alongside JSON-marshalled SQL + params, then
                    // convert the JSON-shaped result envelope back
                    // through `json_to_value`. The opacity gate in
                    // `conv.rs` ensures that user tools NOT in the
                    // stdlib set cannot mint handles through JSON.
                    dispatch_stdlib_db_tool(
                        self.runtime,
                        callee_name,
                        &arg_values,
                        result_decode_ty,
                        &self.types_by_id,
                        span,
                    )
                    .await?
                } else if is_stdlib_json_tool(callee_name) {
                    // Phase 33R5b-a — typed-Value dispatch for the
                    // executing JSON stdlib tools. `json_parse`
                    // returns `Value::JsonValue(Arc<...>)` wrapped
                    // in `Value::ResultOk` / `Value::ResultErr`;
                    // `json_get_*` extract the Arc and return
                    // typed Result values; `json_object_new`
                    // returns `Value::JsonBuilder(Arc<Mutex<...>>)`;
                    // `json_object_set_*` mutate and return the
                    // same builder; `json_object_finish` returns
                    // a `String` snapshot.
                    dispatch_stdlib_json_tool(
                        self.runtime,
                        callee_name,
                        &arg_values,
                        span,
                    )
                    .await?
                } else if corvid_runtime::runtime::is_stdlib_secret_value_tool(callee_name) {
                    secret_tools::dispatch_secret_value_tool(self.runtime, callee_name, json_args, &tool.return_ty, span).await?
                } else {
                    // A `Secret` argument reaches the implementation as its
                    // text; every record of the call holds `json_args`.
                    let revealed =
                        secret_tools::revealed_arguments(tool, &json_args, &arg_values, &self.types_by_id, span)?;
                    echo_scrub = revealed.clone();
                    // An imported Python function is reached by its
                    // `python:` name, through the spec `new` installed:
                    // the path a built program takes too.
                    let outcome = if corvid_ir::holds_secret(&tool.return_ty, &self.types_by_id) {
                        // Read before it is recorded, so the text of a
                        // secret in the reply is written nowhere.
                        let types_by_id = &self.types_by_id;
                        let read = |reply: &serde_json::Value| tool_json::read_reply(callee_name, reply, result_decode_ty, types_by_id);
                        self.runtime.call_tool_that_may_answer_a_secret(callee_name, json_args, revealed, &read).await
                    } else if let Some(revealed) = revealed {
                        self.runtime.call_tool_revealing_secrets(callee_name, json_args, revealed).await
                    } else {
                        self.runtime.call_tool(callee_name, json_args).await
                    }
                        .map_err(|e| InterpError::new(InterpErrorKind::Runtime(e), span));
                    // Circuit-breaker accounting (slice 50k): a
                    // runtime error or an Err-envelope result counts
                    // as one consecutive failure; anything else
                    // resets the tool's count.
                    if tool.breaker.is_some() {
                        let failed = match &outcome {
                            Err(_) => true,
                            Ok(json) => json.get("tag").and_then(|t| t.as_str()) == Some("err"),
                        };
                        let mut state =
                            self.breaker_state.lock().expect("breaker state poisoned");
                        let count = state.entry(callee_name.to_string()).or_insert(0);
                        if failed {
                            *count += 1;
                        } else {
                            *count = 0;
                        }
                    }
                    let result = outcome?;
                    tool_json::tool_result(result, result_decode_ty, &self.types_by_id).map_err(|e| {
                        InterpError::new(
                            InterpErrorKind::UnusableReply(corvid_public_json::unusable_answer("tool", callee_name, &e.to_string())),
                            span,
                        )
                    })?
                };
                let elapsed_ms = start.elapsed().as_millis() as u64;
                if self.should_yield_boundary() {
                    // The debugger sees the answer as the tool sent it.
                    let result = tool_json::debugger_view(&result_value, result_decode_ty, &self.types_by_id);
                    let result = match &echo_scrub {
                        Some(revealed) => revealed.scrub_json(result),
                        None => result,
                    };
                    let action = self
                        .maybe_yield(StepEvent::AfterToolCall {
                            tool_name: callee_name.to_string(),
                            result: result.clone(),
                            result_confidence: 1.0,
                            elapsed_ms,
                            span,
                        })
                        .await?;
                    if let StepAction::Override(val) = action {
                        let value = json_to_value(val, result_decode_ty, &self.types_by_id)
                            .map_err(|e| {
                                InterpError::new(
                                    InterpErrorKind::Marshal(format!(
                                        "tool `{callee_name}` override: {e}"
                                    )),
                                    span,
                                )
                            })?;
                        return Ok(ExprFlow::Value(maybe_ground_tool_result(
                            tool,
                            callee_name,
                            value,
                            &self.types_by_id,
                        )));
                    }
                }

                // If the tool has a `retrieval` effect (data: grounded),
                // wrap the result in Grounded with a provenance chain.
                Ok(ExprFlow::Value(maybe_ground_tool_result(
                    tool,
                    callee_name,
                    result_value,
                    &self.types_by_id,
                )))
            },
            IrCallKind::Prompt { def_id, .. } => {
                self.dispatch_prompt_expr(*def_id, callee_name, &arg_values, span)
                    .await
            },
            // A local model file (B51): its inputs are tensors, it runs and
            // is traced through the runtime, and a replay is served its
            // recorded outputs without the model.
            IrCallKind::Model { name, declared_in } => {
                let corvid_models::LoadedModel::Tensors(file) = self.opened_model(name, declared_in.as_deref(), span)? else {
                    return Err(InterpError::new(
                        InterpErrorKind::DispatchFailed(format!("`{name}` is a tokenizer, not a model")),
                        span,
                    ));
                };
                let mut inputs = Vec::with_capacity(arg_values.len());
                for value in &arg_values {
                    match value {
                        Value::Tensor(tensor) => inputs.push((**tensor).clone()),
                        other => {
                            return Err(InterpError::new(
                                InterpErrorKind::DispatchFailed(format!(
                                    "the model `{name}` takes tensors, but was given a `{}`",
                                    other.type_name()
                                )),
                                span,
                            ))
                        }
                    }
                }
                // The record's fields, in the file's order, carry the names
                // the import gave the outputs (model output names OM-1);
                // the trace keeps the file's own names.
                let names: Vec<String> = match result_ty {
                    Type::ModelOutputs(outputs) => outputs.fields.iter().map(|(field, _)| field.clone()).collect(),
                    _ => file.signature().outputs.iter().map(|output| output.name.clone()).collect(),
                };
                let outputs = self
                    .runtime
                    .call_model(name, file, inputs)
                    .await
                    .map_err(|e| InterpError::new(InterpErrorKind::Runtime(e), span))?;
                Ok(ExprFlow::Value(model_files::model_result(name, names, outputs).map_err(|message| {
                    InterpError::new(InterpErrorKind::DispatchFailed(message), span)
                })?))
            },
            IrCallKind::Tokenizer { name, operation, declared_in } => {
                self.call_tokenizer(name, *operation, declared_in.as_deref(), &arg_values, span).await
            },
            IrCallKind::Transcribe { name, declared_in } => self.call_transcribe(name, declared_in.as_deref(), &arg_values, span).await,
            IrCallKind::Rerank { name, declared_in } => self.call_rerank(name, declared_in.as_deref(), arg_values, span).await,
            IrCallKind::TranscribeHosted { model } => self.call_transcribe_hosted(model, &arg_values, span).await,
            IrCallKind::Draw { model } => {
                let prompt = match arg_values.as_slice() {
                    [Value::String(prompt)] => prompt.to_string(),
                    _ => return Err(InterpError::new(InterpErrorKind::DispatchFailed(format!("`{model}.draw` takes one prompt")), span)),
                };
                let image = self.runtime.draw(model, &prompt).await.map_err(|e| InterpError::new(InterpErrorKind::Runtime(e), span))?;
                Ok(ExprFlow::Value(Value::Bytes(corvid_crypto::Bytes::new(&image))))
            },
            IrCallKind::Speak { model } => {
                let text = match arg_values.as_slice() {
                    [Value::String(text)] => text.to_string(),
                    _ => return Err(InterpError::new(InterpErrorKind::DispatchFailed(format!("`{model}.speak` takes one text")), span)),
                };
                let audio = self.runtime.speak(model, &text).await.map_err(|e| InterpError::new(InterpErrorKind::Runtime(e), span))?;
                Ok(ExprFlow::Value(Value::Bytes(corvid_crypto::Bytes::new(&audio))))
            },
            IrCallKind::Embed { model } => {
                let text = match arg_values.as_slice() {
                    [Value::String(text)] => text.to_string(),
                    _ => {
                        return Err(InterpError::new(
                            InterpErrorKind::DispatchFailed(format!("`{model}.embed` takes one text")),
                            span,
                        ))
                    }
                };
                let vector = self.runtime.embed(model, &text).await.map_err(|e| InterpError::new(InterpErrorKind::Runtime(e), span))?;
                Ok(ExprFlow::Value(Value::Tensor(std::sync::Arc::new(vector))))
            },
            IrCallKind::Agent { def_id } => {
                let agent = self.agents_by_id.get(def_id).copied().ok_or_else(|| {
                    InterpError::new(
                        InterpErrorKind::DispatchFailed(format!(
                            "agent `{callee_name}` is missing from the IR"
                        )),
                        span,
                    )
                })?;
                // A test's own call to an action is decided for the test's
                // caller first, before anything of the action runs.
                let arg_values = self.as_the_tests_caller(agent, arg_values, span)?;

                if self.should_yield_boundary() {
                    let json_args: Vec<serde_json::Value> =
                        arg_values.iter().map(value_to_json).collect();
                    self.maybe_yield(StepEvent::BeforeAgentCall {
                        agent_name: callee_name.to_string(),
                        args: json_args,
                        input_confidence: composed_confidence(&arg_values),
                        span,
                    })
                    .await?;
                }
                self.check_action_caller(agent, &arg_values, span)?;

                let mut sub = Interpreter::new(self.ir, self.runtime);
                sub.mock_tools = self.mock_tools.clone();
                sub.breaker_state = Arc::clone(&self.breaker_state);
                sub.step_budget = self.step_budget.clone();
                sub.budget_unit = self.budget_unit;
                sub.call_depth = self.call_depth + 1;
                if sub.step_budget.is_some() {
                    if sub.call_depth > BUDGETED_CALL_DEPTH {
                        return Err(InterpError::new(InterpErrorKind::StepLimit, span));
                    }
                } else if sub.call_depth > stack_room::NESTED_CALL_LIMIT {
                    return Err(InterpError::new(
                        InterpErrorKind::CallsNestTooDeep { limit: stack_room::NESTED_CALL_LIMIT },
                        span,
                    ));
                }
                sub.waiting_on = Arc::clone(&self.waiting_on);
                sub.test_fallbacks = self.test_fallbacks.as_ref().map(|_| Box::default());
                // Propagate the `parallel` arm's reversibility + cancel
                // flags into sub-agent calls (slice 52d-2), so an arm
                // that reaches an irreversible tool THROUGH an agent call
                // is still marked as crossed, and a reversible arm still
                // cancels cooperatively no matter how deep the call.
                sub.arm_gate = self.arm_gate.clone();
                // The callee runs inside every budget the caller does.
                sub.enclosing_budgets = self.budgets_for_callee();
                // An agent called inside an `atomic:` block writes inside it.
                sub.table_transaction = self.table_transaction.clone();
                // Propagate the step controller into sub-agent calls so
                // step-through continues across agent boundaries.
                if let Some(ref stepper) = self.stepper {
                    sub.stepper = Some(StepController::new(
                        Arc::clone(&stepper.hook_ref()),
                        stepper.mode,
                    ));
                }
                sub.bind_params(agent, arg_values)?;
                // The call is a frame in the run's trace: it appears, with
                // its steps nested under it, once it records a step.
                let tracer = self.runtime.tracer().clone();
                let result = corvid_runtime::agent_frames::within_agent(&tracer, callee_name, sub.run_body(agent))
                    .await
                    .map(ExprFlow::Value);
                if let (Some(check), Some(child)) = (&mut self.test_fallbacks, &mut sub.test_fallbacks) {
                    check.received(span, child);
                }
                // What the callee spent was spent by this agent's call tree.
                // Each budget was already held to it as it was spent, so this
                // only records it.
                self.cost_used = add_spend(self.cost_used, sub.cost_used, span)?;
                self.add_to_stream_sink(sub.cost_used);
                // A streaming agent's body spends after its call returned:
                // its count is this agent's to fold in (NS-6b-3).
                self.opened_streams.append(&mut sub.opened_streams);

                if self.should_yield_boundary() {
                    let result_json = match &result {
                        Ok(ExprFlow::Value(v)) => value_to_json(v),
                        _ => serde_json::Value::Null,
                    };
                    self.maybe_yield(StepEvent::AfterAgentCall {
                        agent_name: callee_name.to_string(),
                        result: result_json,
                        result_confidence: result
                            .as_ref()
                            .ok()
                            .and_then(|flow| match flow {
                                ExprFlow::Value(value) => Some(value_confidence(value)),
                                ExprFlow::Propagate(value) => Some(value_confidence(value)),
                            })
                            .unwrap_or(1.0),
                        span,
                    })
                    .await?;
                }

                result
            },
            IrCallKind::Fixture { def_id } => {
                let fixture = self.fixtures_by_id.get(def_id).copied().ok_or_else(|| {
                    InterpError::new(
                        InterpErrorKind::DispatchFailed(format!(
                            "fixture `{callee_name}` is missing from the IR"
                        )),
                        span,
                    )
                })?;
                let mut sub = Interpreter::new(self.ir, self.runtime);
                sub.mock_tools = self.mock_tools.clone();
                sub.step_budget = self.step_budget.clone();
                sub.budget_unit = self.budget_unit;
                sub.call_depth = self.call_depth + 1;
                sub.waiting_on = Arc::clone(&self.waiting_on);
                sub.test_fallbacks = self.test_fallbacks.as_ref().map(|_| Box::default());
                sub.bind_ir_params(callee_name, &fixture.params, arg_values, span)?;
                let result = sub.eval_block(&fixture.body).await;
                if let (Some(check), Some(child)) = (&mut self.test_fallbacks, &mut sub.test_fallbacks) {
                    check.received(span, child);
                }
                result.and_then(|flow| match flow {
                    Flow::Return(value) => Ok(ExprFlow::Value(value)),
                    Flow::Normal => Ok(ExprFlow::Value(Value::Nothing)),
                    Flow::Break | Flow::Continue => Err(InterpError::new(
                        InterpErrorKind::Other("loop control flow escaped fixture body".into()),
                        fixture.span,
                    )),
                })
            },
            // Sum-variant construction (45h): positional payload,
            // variant metadata from the owning IrType.
            // A table write's conflict (B09): compiler-known, so its
            // cases come from `ConflictCase` rather than a declaration.
            IrCallKind::EnumConstructor { def_id, variant_index } if *def_id == corvid_types::CONFLICT_TYPE_ID => {
                let case = corvid_types::ConflictCase::ALL.get(*variant_index as usize).copied().ok_or_else(|| {
                    InterpError::new(
                        InterpErrorKind::DispatchFailed(format!("conflict case {variant_index} does not exist")),
                        span,
                    )
                })?;
                Ok(ExprFlow::Value(Value::conflict(case, arg_values.into_iter().next())))
            },
            IrCallKind::EnumConstructor {
                def_id,
                variant_index,
            } => {
                let ir_type = self.types_by_id.get(def_id).copied().ok_or_else(|| {
                    InterpError::new(
                        InterpErrorKind::DispatchFailed(format!(
                            "sum type for variant `{callee_name}` is missing from the IR"
                        )),
                        span,
                    )
                })?;
                let variant = ir_type
                    .variants
                    .get(*variant_index as usize)
                    .ok_or_else(|| {
                        InterpError::new(
                            InterpErrorKind::DispatchFailed(format!(
                                "variant index {variant_index} out of range for `{}`",
                                ir_type.name
                            )),
                            span,
                        )
                    })?;
                if arg_values.len() != variant.fields.len() {
                    return Err(InterpError::new(
                        InterpErrorKind::DispatchFailed(format!(
                            "variant `{callee_name}` expects {} field(s), got {}",
                            variant.fields.len(),
                            arg_values.len(),
                        )),
                        span,
                    ));
                }
                for (field, value) in variant.fields.iter().zip(&arg_values) {
                    self.hold_field(&variant.name, field, value, span).await?;
                }
                Ok(ExprFlow::Value(Value::Enum(crate::value::EnumValue::new(
                    ir_type.id,
                    ir_type.name.clone(),
                    *variant_index,
                    variant.name.clone(),
                    arg_values,
                ))))
            },
            IrCallKind::StructConstructor { def_id } => {
                // Build a `Value::Struct` from the constructor args, in
                // field declaration order (mirrors the codegen-cl
                // lowering's store-at-offset pattern).
                let ir_type = self.types_by_id.get(def_id).copied().ok_or_else(|| {
                    InterpError::new(
                        InterpErrorKind::DispatchFailed(format!(
                            "struct type `{callee_name}` is missing from the IR"
                        )),
                        span,
                    )
                })?;
                if arg_values.len() != ir_type.fields.len() {
                    return Err(InterpError::new(
                        InterpErrorKind::DispatchFailed(format!(
                            "struct constructor `{callee_name}` expects {} field(s), got {}",
                            ir_type.fields.len(),
                            arg_values.len(),
                        )),
                        span,
                    ));
                }
                for (field, value) in ir_type.fields.iter().zip(&arg_values) {
                    self.hold_field(&ir_type.name, field, value, span).await?;
                }
                let fields: Vec<(String, Value)> = ir_type
                    .fields
                    .iter()
                    .zip(arg_values.into_iter())
                    .map(|(f, v)| (f.name.clone(), v))
                    .collect();
                Ok(ExprFlow::Value(Value::Struct(
                    crate::value::StructValue::new(ir_type.id, ir_type.name.clone(), fields),
                )))
            },
            // Closure call (slice 45j): `f(x)` where `f` is a
            // function-typed local holding a closure value.
            IrCallKind::ClosureLocal { local_id, .. } => {
                let callee = self.env.lookup(*local_id).ok_or_else(|| {
                    InterpError::new(InterpErrorKind::UndefinedLocal(*local_id), span)
                })?;
                let Value::Closure(closure) = callee else {
                    return Err(InterpError::new(
                        InterpErrorKind::DispatchFailed(format!(
                            "`{callee_name}` is not a function (runtime type `{}`)",
                            callee.type_name()
                        )),
                        span,
                    ));
                };
                let result = self.apply_closure(&closure, arg_values, span).await?;
                Ok(ExprFlow::Value(result))
            },
            // A function value that is not a name: its value is the first
            // argument, already evaluated with the others.
            IrCallKind::ClosureValue { .. } => {
                let mut arg_values = arg_values;
                let callee = if arg_values.is_empty() { Value::Nothing } else { arg_values.remove(0) };
                let Value::Closure(closure) = callee else {
                    return Err(InterpError::new(
                        InterpErrorKind::DispatchFailed(format!("a call's callee is a `{}`, not a function", callee.type_name())),
                        span,
                    ));
                };
                let result = self.apply_closure(&closure, arg_values, span).await?;
                Ok(ExprFlow::Value(result))
            },
            IrCallKind::Unknown => {
                let _ = result_ty;
                Err(InterpError::new(
                    InterpErrorKind::DispatchFailed(format!(
                        "call to `{callee_name}` did not resolve to a tool, prompt, or agent"
                    )),
                    span,
                ))
            },
        }
    }
}

impl Interpreter<'_> {
    /// The `Failure` a fallback reads for the outage `error`: its kind,
    /// the call it came out of (empty when the attempt expired before any
    /// call started), and its message as a trace records it, every secret
    /// it holds replaced, so a fallback that shows it to a person or a
    /// model shows no secret.
    fn failure_value(&self, error: &InterpError) -> Value {
        let kind = error
            .kind
            .outage_kind()
            .expect("only an outage reaches a fallback, and every outage has a kind");
        let message = self.runtime.tracer().redact_text(&error.kind.to_string());
        Value::failure(kind, error.failed_call().unwrap_or_default(), message)
    }
}

/// Whether a call reaches the world outside the program: a tool, a
/// connector operation, a prompt or a model. Only such a call can be the
/// one a timeout waited on, or the call a `Failure` names. Every kind is
/// listed, so a new one is decided here.
fn calls_outside(kind: &IrCallKind) -> bool {
    match kind {
        IrCallKind::Tool { .. }
        | IrCallKind::Prompt { .. }
        | IrCallKind::Model { .. }
        | IrCallKind::Tokenizer { .. }
        | IrCallKind::Transcribe { .. }
        | IrCallKind::Embed { .. }
        | IrCallKind::TranscribeHosted { .. }
        | IrCallKind::Speak { .. }
        | IrCallKind::Draw { .. }
        | IrCallKind::Rerank { .. } => true,
        IrCallKind::Agent { .. }
        | IrCallKind::Fixture { .. }
        | IrCallKind::EnumConstructor { .. }
        | IrCallKind::StructConstructor { .. }
        | IrCallKind::ClosureLocal { .. }
        | IrCallKind::ClosureValue { .. }
        | IrCallKind::Unknown => false,
    }
}

// ============================================================================
// Phase 33S3b — typed-Value dispatch for the executing SQLite
// stdlib tools (`db_open` / `db_query` / `db_execute`).
//
// These three tools cannot round-trip through the JSON
// `runtime.call_tool` path because their signatures carry
// `Value::DbHandle(Arc<DbHandleInner>)` — the opaque, refcounted
// handle whose underlying connection lives in the runtime's
// `DbHandleRegistry`. The opacity gate in `conv.rs`
// (`json_to_value` refusing `Type::DbHandle`) is the load-bearing
// security property; this dispatch helper is the trusted path
// that bypasses the gate for stdlib calls only.
//
// `is_stdlib_db_tool` is the exact-name gate (mirrors
// `is_stdlib_io_tool` / `is_stdlib_http_tool` in
// `corvid-runtime`). User-defined tools whose names happen to
// start with `db_` fall through to the normal JSON dispatch path.
// ============================================================================

fn is_stdlib_db_tool(name: &str) -> bool {
    matches!(name, "db_open" | "db_query" | "db_query_rows" | "db_execute")
}

async fn dispatch_stdlib_db_tool(
    runtime: &Runtime,
    callee_name: &str,
    arg_values: &[Value],
    result_decode_ty: &Type,
    types_by_id: &HashMap<DefId, &corvid_ir::IrType>,
    span: Span,
) -> Result<Value, InterpError> {
    match callee_name {
        "db_open" => {
            let path = match arg_values.first() {
                Some(Value::String(s)) => s.to_string(),
                _ => {
                    return Err(InterpError::new(
                        InterpErrorKind::Other(
                            "db_open expected one String path argument".into(),
                        ),
                        span,
                    ))
                }
            };
            // Slice 47h: open failures are Err VALUES, not traps.
            match runtime.db_open_tool(path).await {
                Ok(handle) => Ok(Value::ResultOk(BoxedValue::new(Value::DbHandle(handle)))),
                Err(e) => Ok(Value::ResultErr(BoxedValue::new(Value::String(
                    std::sync::Arc::from(e.to_string()),
                )))),
            }
        }
        "db_query" | "db_query_rows" | "db_execute" => {
            let handle = match arg_values.first() {
                Some(Value::DbHandle(arc)) => arc.clone(),
                _ => {
                    return Err(InterpError::new(
                        InterpErrorKind::Other(format!(
                            "{callee_name} expected its first argument to be a DbHandle \
                             (only `db_open` mints valid handles)"
                        )),
                        span,
                    ))
                }
            };
            let sql = match arg_values.get(1) {
                Some(Value::String(s)) => s.to_string(),
                _ => {
                    return Err(InterpError::new(
                        InterpErrorKind::Other(format!(
                            "{callee_name} expected its second argument to be a String SQL \
                             statement"
                        )),
                        span,
                    ))
                }
            };
            // A parameter the database cannot take is the call's `Err`, as
            // a statement it refuses is.
            let params = match DbValue::from_params(&db_params_as_json(arg_values.get(2), callee_name, span)?) {
                Ok(params) => params,
                Err(e) => return Ok(Value::ResultErr(BoxedValue::new(Value::String(std::sync::Arc::from(e.to_string()))))),
            };
            // Slice 47h: SQL/binding failures are Err VALUES. The
            // declared return is Result<T, String>; decode the ok
            // payload against T (the Result wrapper is typed-Value
            // side, not JSON side).
            let ok_decode_ty = match result_decode_ty {
                Type::Result(ok, _) => ok.as_ref(),
                other => other,
            };
            let result_json = if callee_name == "db_query" {
                runtime.db_query_tool(&handle, sql, params).await
            } else if callee_name == "db_query_rows" {
                runtime.db_query_rows_tool(&handle, sql, params).await
            } else {
                runtime.db_execute_tool(&handle, sql, params).await
            };
            match result_json {
                Ok(json) => {
                    let ok_value =
                        json_to_value(json, ok_decode_ty, types_by_id).map_err(|e| {
                            InterpError::new(
                                InterpErrorKind::UnusableReply(corvid_public_json::unusable_answer("tool", callee_name, &e.to_string())),
                                span,
                            )
                        })?;
                    Ok(Value::ResultOk(BoxedValue::new(ok_value)))
                }
                Err(e) => Ok(Value::ResultErr(BoxedValue::new(Value::String(
                    std::sync::Arc::from(e.to_string()),
                )))),
            }
        }
        other => Err(InterpError::new(
            InterpErrorKind::DispatchFailed(format!(
                "stdlib db dispatch reached unknown name `{other}` — gate-keeper drift"
            )),
            span,
        )),
    }
}

/// A `List<DbParam>` Corvid value as the JSON
/// [`DbValue::from_params`], the runtime's one rule, binds from; native
/// code hands it the same. Each `DbParam` carries a `value_kind`
/// discriminator naming which value field is valid; the typed
/// `db_param_int` / `db_param_text` / `db_param_float` /
/// `db_param_bool` / `db_param_null` constructors in `std/db.cor`
/// set the discriminator + the relevant value field.
///
/// This is where parameter binding stays injection-safe: a
/// `DbParam` whose `string_value` carries SQL syntax
/// (`"'; DROP TABLE users; --"`) is converted to
/// `DbValue::Text(...)` and threaded through
/// `rusqlite::params_from_iter` — never interpolated into the
/// SQL string. The 33S3b plumbing test
/// `db_param_text_with_sql_metacharacters_is_bound_as_data`
/// pins this property.
fn db_params_as_json(
    arg: Option<&Value>,
    callee_name: &str,
    span: Span,
) -> Result<Vec<serde_json::Value>, InterpError> {
    let Some(Value::List(items)) = arg else {
        return Err(InterpError::new(
            InterpErrorKind::Other(format!(
                "{callee_name} expected its third argument to be a List<DbParam>"
            )),
            span,
        ));
    };
    let mut out = Vec::new();
    for item in items.iter_cloned().into_iter() {
        if !matches!(item, Value::Struct(_)) {
            return Err(InterpError::new(
                InterpErrorKind::Other(format!(
                    "{callee_name} list element is not a DbParam struct"
                )),
                span,
            ));
        }
        out.push(value_to_json(&item));
    }
    Ok(out)
}

// ============================================================================
// Phase 33R5b-a — typed-Value dispatch for the executing JSON
// stdlib tools (`json_parse` / `json_get_*` / `json_object_new`
// / `json_object_set_*` / `json_object_finish`).
//
// `is_stdlib_json_tool` is the exact-name gate (mirrors
// `is_stdlib_io_tool` / `is_stdlib_http_tool` / `is_stdlib_db_tool`).
// User-defined tools whose names happen to start with `json_`
// fall through to the normal JSON dispatch path.
// ============================================================================

pub fn is_stdlib_json_tool(name: &str) -> bool {
    matches!(
        name,
        "json_parse"
            | "json_get_int"
            | "json_get_float"
            | "json_get_string"
            | "json_get_bool"
            | "json_get_object"
            | "json_get_array"
            | "json_object_new"
            | "json_object_set_int"
            | "json_object_set_float"
            | "json_object_set_string"
            | "json_object_set_bool"
            | "json_object_finish"
    )
}

async fn dispatch_stdlib_json_tool(
    runtime: &Runtime,
    callee_name: &str,
    arg_values: &[Value],
    span: Span,
) -> Result<Value, InterpError> {
    match callee_name {
        "json_parse" => {
            let text = expect_string_arg(arg_values, 0, callee_name, span)?;
            let result = runtime
                .json_parse_tool(text)
                .await
                .map_err(|e| InterpError::new(InterpErrorKind::Runtime(e), span))?;
            Ok(wrap_result_arc_json(result))
        }
        "json_get_int" => {
            let handle = expect_json_value_arg(arg_values, 0, callee_name, span)?;
            let field = expect_string_arg(arg_values, 1, callee_name, span)?;
            let result = runtime
                .json_get_int_tool(&handle, field)
                .await
                .map_err(|e| InterpError::new(InterpErrorKind::Runtime(e), span))?;
            Ok(wrap_result_int(result))
        }
        "json_get_float" => {
            let handle = expect_json_value_arg(arg_values, 0, callee_name, span)?;
            let field = expect_string_arg(arg_values, 1, callee_name, span)?;
            let result = runtime
                .json_get_float_tool(&handle, field)
                .await
                .map_err(|e| InterpError::new(InterpErrorKind::Runtime(e), span))?;
            Ok(wrap_result_float(result))
        }
        "json_get_string" => {
            let handle = expect_json_value_arg(arg_values, 0, callee_name, span)?;
            let field = expect_string_arg(arg_values, 1, callee_name, span)?;
            let result = runtime
                .json_get_string_tool(&handle, field)
                .await
                .map_err(|e| InterpError::new(InterpErrorKind::Runtime(e), span))?;
            Ok(wrap_result_string(result))
        }
        "json_get_bool" => {
            let handle = expect_json_value_arg(arg_values, 0, callee_name, span)?;
            let field = expect_string_arg(arg_values, 1, callee_name, span)?;
            let result = runtime
                .json_get_bool_tool(&handle, field)
                .await
                .map_err(|e| InterpError::new(InterpErrorKind::Runtime(e), span))?;
            Ok(wrap_result_bool(result))
        }
        "json_get_object" => {
            let handle = expect_json_value_arg(arg_values, 0, callee_name, span)?;
            let field = expect_string_arg(arg_values, 1, callee_name, span)?;
            let result = runtime
                .json_get_object_tool(&handle, field)
                .await
                .map_err(|e| InterpError::new(InterpErrorKind::Runtime(e), span))?;
            Ok(wrap_result_arc_json(result))
        }
        "json_get_array" => {
            let handle = expect_json_value_arg(arg_values, 0, callee_name, span)?;
            let field = expect_string_arg(arg_values, 1, callee_name, span)?;
            let result = runtime
                .json_get_array_tool(&handle, field)
                .await
                .map_err(|e| InterpError::new(InterpErrorKind::Runtime(e), span))?;
            Ok(wrap_result_array(result))
        }
        "json_object_new" => {
            let builder = runtime
                .json_object_new_tool()
                .await
                .map_err(|e| InterpError::new(InterpErrorKind::Runtime(e), span))?;
            Ok(Value::JsonBuilder(builder))
        }
        "json_object_set_int" => {
            let builder = expect_json_builder_arg(arg_values, 0, callee_name, span)?;
            let key = expect_string_arg(arg_values, 1, callee_name, span)?;
            let value = expect_int_arg(arg_values, 2, callee_name, span)?;
            let result = runtime
                .json_object_set_int_tool(builder, key, value)
                .await
                .map_err(|e| InterpError::new(InterpErrorKind::Runtime(e), span))?;
            Ok(Value::JsonBuilder(result))
        }
        "json_object_set_float" => {
            let builder = expect_json_builder_arg(arg_values, 0, callee_name, span)?;
            let key = expect_string_arg(arg_values, 1, callee_name, span)?;
            let value = expect_float_arg(arg_values, 2, callee_name, span)?;
            let result = runtime
                .json_object_set_float_tool(builder, key, value)
                .await
                .map_err(|e| InterpError::new(InterpErrorKind::Runtime(e), span))?;
            Ok(Value::JsonBuilder(result))
        }
        "json_object_set_string" => {
            let builder = expect_json_builder_arg(arg_values, 0, callee_name, span)?;
            let key = expect_string_arg(arg_values, 1, callee_name, span)?;
            let value = expect_string_arg(arg_values, 2, callee_name, span)?;
            let result = runtime
                .json_object_set_string_tool(builder, key, value)
                .await
                .map_err(|e| InterpError::new(InterpErrorKind::Runtime(e), span))?;
            Ok(Value::JsonBuilder(result))
        }
        "json_object_set_bool" => {
            let builder = expect_json_builder_arg(arg_values, 0, callee_name, span)?;
            let key = expect_string_arg(arg_values, 1, callee_name, span)?;
            let value = expect_bool_arg(arg_values, 2, callee_name, span)?;
            let result = runtime
                .json_object_set_bool_tool(builder, key, value)
                .await
                .map_err(|e| InterpError::new(InterpErrorKind::Runtime(e), span))?;
            Ok(Value::JsonBuilder(result))
        }
        "json_object_finish" => {
            let builder = expect_json_builder_arg(arg_values, 0, callee_name, span)?;
            let result = runtime
                .json_object_finish_tool(&builder)
                .await
                .map_err(|e| InterpError::new(InterpErrorKind::Runtime(e), span))?;
            Ok(Value::String(Arc::from(result.as_str())))
        }
        other => Err(InterpError::new(
            InterpErrorKind::DispatchFailed(format!(
                "stdlib json dispatch reached unknown name `{other}` — gate-keeper drift"
            )),
            span,
        )),
    }
}

fn expect_string_arg(
    args: &[Value],
    index: usize,
    callee: &str,
    span: Span,
) -> Result<String, InterpError> {
    match args.get(index) {
        Some(Value::String(s)) => Ok(s.to_string()),
        _ => Err(InterpError::new(
            InterpErrorKind::Other(format!(
                "{callee} expected argument {index} to be a String"
            )),
            span,
        )),
    }
}

fn expect_int_arg(
    args: &[Value],
    index: usize,
    callee: &str,
    span: Span,
) -> Result<i64, InterpError> {
    match args.get(index) {
        Some(Value::Int(n)) => Ok(*n),
        _ => Err(InterpError::new(
            InterpErrorKind::Other(format!(
                "{callee} expected argument {index} to be an Int"
            )),
            span,
        )),
    }
}

fn expect_float_arg(
    args: &[Value],
    index: usize,
    callee: &str,
    span: Span,
) -> Result<f64, InterpError> {
    match args.get(index) {
        Some(Value::Float(f)) => Ok(*f),
        Some(Value::Int(n)) => Ok(*n as f64),
        _ => Err(InterpError::new(
            InterpErrorKind::Other(format!(
                "{callee} expected argument {index} to be a Float"
            )),
            span,
        )),
    }
}

fn expect_bool_arg(
    args: &[Value],
    index: usize,
    callee: &str,
    span: Span,
) -> Result<bool, InterpError> {
    match args.get(index) {
        Some(Value::Bool(b)) => Ok(*b),
        _ => Err(InterpError::new(
            InterpErrorKind::Other(format!(
                "{callee} expected argument {index} to be a Bool"
            )),
            span,
        )),
    }
}

fn expect_json_value_arg(
    args: &[Value],
    index: usize,
    callee: &str,
    span: Span,
) -> Result<Arc<serde_json::Value>, InterpError> {
    match args.get(index) {
        Some(Value::JsonValue(arc)) => Ok(arc.clone()),
        _ => Err(InterpError::new(
            InterpErrorKind::Other(format!(
                "{callee} expected argument {index} to be a JsonValue (only `json_parse` mints these)"
            )),
            span,
        )),
    }
}

fn expect_json_builder_arg(
    args: &[Value],
    index: usize,
    callee: &str,
    span: Span,
) -> Result<
    Arc<std::sync::Mutex<serde_json::Map<String, serde_json::Value>>>,
    InterpError,
> {
    match args.get(index) {
        Some(Value::JsonBuilder(arc)) => Ok(arc.clone()),
        _ => Err(InterpError::new(
            InterpErrorKind::Other(format!(
                "{callee} expected argument {index} to be a JsonBuilder (only `json_object_new` mints these)"
            )),
            span,
        )),
    }
}

/// Wrap a `Result<Arc<serde_json::Value>, String>` into a Corvid
/// `Result<JsonValue, String>` Value. The Ok branch becomes a
/// `Value::ResultOk(BoxedValue(Value::JsonValue(arc)))`, the Err
/// branch becomes `Value::ResultErr(BoxedValue(Value::String))`.
fn wrap_result_arc_json(
    result: Result<Arc<serde_json::Value>, String>,
) -> Value {
    match result {
        Ok(arc) => Value::ResultOk(BoxedValue::new(Value::JsonValue(arc))),
        Err(msg) => Value::ResultErr(BoxedValue::new(Value::String(Arc::from(msg.as_str())))),
    }
}

fn wrap_result_int(result: Result<i64, String>) -> Value {
    match result {
        Ok(n) => Value::ResultOk(BoxedValue::new(Value::Int(n))),
        Err(msg) => Value::ResultErr(BoxedValue::new(Value::String(Arc::from(msg.as_str())))),
    }
}

fn wrap_result_float(result: Result<f64, String>) -> Value {
    match result {
        Ok(f) => Value::ResultOk(BoxedValue::new(Value::Float(f))),
        Err(msg) => Value::ResultErr(BoxedValue::new(Value::String(Arc::from(msg.as_str())))),
    }
}

fn wrap_result_string(result: Result<String, String>) -> Value {
    match result {
        Ok(s) => Value::ResultOk(BoxedValue::new(Value::String(Arc::from(s.as_str())))),
        Err(msg) => Value::ResultErr(BoxedValue::new(Value::String(Arc::from(msg.as_str())))),
    }
}

fn wrap_result_bool(result: Result<bool, String>) -> Value {
    match result {
        Ok(b) => Value::ResultOk(BoxedValue::new(Value::Bool(b))),
        Err(msg) => Value::ResultErr(BoxedValue::new(Value::String(Arc::from(msg.as_str())))),
    }
}

fn wrap_result_array(
    result: Result<Vec<Arc<serde_json::Value>>, String>,
) -> Value {
    match result {
        Ok(arcs) => {
            let list_items: Vec<Value> =
                arcs.into_iter().map(Value::JsonValue).collect();
            Value::ResultOk(BoxedValue::new(Value::List(ListValue::new(list_items))))
        }
        Err(msg) => Value::ResultErr(BoxedValue::new(Value::String(Arc::from(msg.as_str())))),
    }
}


/// Try to match a lowered pattern against a value (slice 45i).
/// Collects bindings without touching the environment so a failed
/// sibling subpattern can't leave partial state; the caller applies
/// them on success.
/// Test hook (46c): segment building without an Interpreter.
#[cfg(test)]
pub(crate) fn prompt_segments_for_test(
    prompt: &corvid_ir::IrPrompt,
    args: &[Value],
) -> Result<crate::interp::prompt::MessageSegments, InterpError> {
    let rendered = String::new();
    let types = std::collections::HashMap::new();
    prompt::build_message_segments(prompt, args, &rendered, &types, corvid_ast::Span::new(0, 0))
}

pub(crate) fn pattern_matches(
    pattern: &IrPattern,
    value: &Value,
    bindings: &mut Vec<(corvid_resolve::LocalId, String, Value)>,
) -> bool {
    pattern_matches_in(pattern, value, bindings, None)
}

/// A part bound out of a grounded value, grounded by the same sources.
fn bound_part(value: &Value, sources: Option<&(crate::ProvenanceChain, f64)>) -> Value {
    let Some((chain, confidence)) = sources else { return value.clone() };
    match value.clone() {
        Value::Grounded(mut already) => {
            already.provenance.merge(chain);
            already.confidence = already.confidence.min(*confidence);
            Value::Grounded(already)
        }
        plain => Value::Grounded(crate::value::GroundedValue::with_confidence(plain, chain.clone(), *confidence)),
    }
}

/// [`pattern_matches`], where `sources` are those of the grounded value
/// this one is a part of. A pattern that takes a grounded value apart
/// looks through the wrapper, and each name it binds is grounded by the
/// value's sources (grounded methods GM-3), as a field read is.
fn pattern_matches_in(
    pattern: &IrPattern,
    value: &Value,
    bindings: &mut Vec<(corvid_resolve::LocalId, String, Value)>,
    sources: Option<&(crate::ProvenanceChain, f64)>,
) -> bool {
    if let (Value::Grounded(grounded), false) = (value, matches!(pattern, IrPattern::Wildcard | IrPattern::Bind { .. } | IrPattern::At { .. })) {
        let mut chain = grounded.provenance.clone();
        let mut confidence = grounded.confidence;
        if let Some((outer, least)) = sources {
            chain.merge(outer);
            confidence = confidence.min(*least);
        }
        return pattern_matches_in(pattern, &grounded.inner.get(), bindings, Some(&(chain, confidence)));
    }
    match pattern {
        IrPattern::Wildcard => true,
        IrPattern::Literal(lit) => {
            let lit_v = eval_literal(lit);
            lit_v == *value
        }
        IrPattern::Bind { local_id, name } => {
            bindings.push((*local_id, name.clone(), bound_part(value, sources)));
            true
        }
        IrPattern::At {
            local_id,
            name,
            inner,
        } => {
            let checkpoint = bindings.len();
            bindings.push((*local_id, name.clone(), bound_part(value, sources)));
            if pattern_matches_in(inner, value, bindings, sources) {
                true
            } else {
                bindings.truncate(checkpoint);
                false
            }
        }
        IrPattern::Variant {
            owner,
            variant_index,
            args,
            ..
        } => {
            let Value::Enum(e) = value else { return false };
            if e.type_id() != *owner || e.variant_index() != *variant_index {
                return false;
            }
            let fields = e.fields_cloned();
            if args.len() != fields.len() {
                return false;
            }
            let checkpoint = bindings.len();
            for (p, v) in args.iter().zip(fields.iter()) {
                if !pattern_matches_in(p, v, bindings, sources) {
                    bindings.truncate(checkpoint);
                    return false;
                }
            }
            true
        }
        IrPattern::Some_(inner) => match value {
            Value::OptionSome(v) => pattern_matches_in(inner, &v.get(), bindings, sources),
            _ => false,
        },
        IrPattern::None_ => matches!(value, Value::OptionNone),
        IrPattern::Ok_(inner) => match value {
            Value::ResultOk(v) => pattern_matches_in(inner, &v.get(), bindings, sources),
            _ => false,
        },
        IrPattern::Err_(inner) => match value {
            Value::ResultErr(v) => pattern_matches_in(inner, &v.get(), bindings, sources),
            _ => false,
        },
        IrPattern::Record { fields } => {
            let Value::Struct(sv) = value else { return false };
            let checkpoint = bindings.len();
            for (fname, sub) in fields {
                let Some(fv) = sv.get_field(fname) else {
                    bindings.truncate(checkpoint);
                    return false;
                };
                if !pattern_matches_in(sub, &fv, bindings, sources) {
                    bindings.truncate(checkpoint);
                    return false;
                }
            }
            true
        }
    }
}

/// Stop the run when a value built or assigned in code breaks its
/// field's refinement (B09): every value of a refined field holds it.
/// The rule is `conv::refinement_breach`, the one decoding uses.
pub(crate) fn hold_refinement(
    type_name: &str,
    field: &corvid_ir::IrField,
    value: &Value,
    span: corvid_ast::Span,
) -> Result<(), InterpError> {
    match (crate::conv::refinement_breach(field, value), &field.refinement) {
        (Some(shown), Some(rule)) => Err(InterpError::new(
            InterpErrorKind::RefinementViolated {
                type_name: type_name.to_string(),
                field: field.name.clone(),
                rule: rule.clone(),
                measured: field.ty.rule_measures(),
                value: shown,
            },
            span,
        )),
        _ => Ok(()),
    }
}

/// `value.field`. A field of a grounded record is grounded by the record's
/// sources and confidence (grounded reads GR-1), so provenance flows into
/// the parts of a value and nothing is laundered.
fn read_field(value: Value, field: &str, span: corvid_ast::Span) -> Result<Value, InterpError> {
    let unknown = |struct_name: String| InterpError::new(InterpErrorKind::UnknownField { struct_name, field: field.to_string() }, span);
    match value {
        Value::Struct(s) => s.get_field(field).ok_or_else(|| unknown(s.type_name().to_string())),
        Value::Partial(p) => p.get_field(field).ok_or_else(|| unknown(p.type_name().to_string())),
        Value::Grounded(grounded) => {
            let part = read_field(grounded.inner.get(), field, span)?;
            Ok(match part {
                Value::Grounded(mut inner) => {
                    inner.provenance.merge(&grounded.provenance);
                    inner.confidence = inner.confidence.min(grounded.confidence);
                    Value::Grounded(inner)
                }
                part => Value::Grounded(crate::value::GroundedValue::with_confidence(part, grounded.provenance, grounded.confidence)),
            })
        }
        other => Err(InterpError::new(InterpErrorKind::TypeMismatch { expected: "struct".into(), got: other.type_name() }, span)),
    }
}
