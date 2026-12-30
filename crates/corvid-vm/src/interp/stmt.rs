use super::expr::{require_bool, require_int};
use super::{Flow, Interpreter};
use crate::errors::{InterpError, InterpErrorKind};
use super::expr::eval_binop;
use crate::step::{StepAction, StepEvent, StmtKind};
use crate::value::{StreamChunk, StreamValue, Value};
use super::stack_room::WithStackRoom;
use async_recursion::async_recursion;
use corvid_ast::{BackpressurePolicy, Span};
use corvid_ir::{IrAgent, IrBlock, IrExpr, IrExprKind, IrPathSeg, IrStmt};
use corvid_types::Type;
use std::sync::Arc;

impl<'ir> Interpreter<'ir> {
    pub(super) async fn run_body(&mut self, agent: &'ir IrAgent) -> Result<Value, InterpError> {
        // Entering a body is a round of a calc rule's budget.
        self.spend_round(agent.span)?;
        let risk = self.ir.actions.iter()
            .find(|action| action.agent == agent.id)
            .and_then(|action| action.approval.as_ref())
            .map(|policy| policy.risk.clone());
        corvid_runtime::approvals::with_declared_risk(risk, self.run_agent_body(agent)).await
    }

    async fn run_agent_body(&mut self, agent: &'ir IrAgent) -> Result<Value, InterpError> {
        if matches!(&agent.return_ty, Type::Stream(_)) {
            return self.spawn_stream_agent(agent).await;
        }
        let saved_budget = self.cost_budget;
        let saved_used = self.cost_used;
        let saved_enclosing = self.enclosing_budgets.len();
        // The budget active here encloses the agent's own, and its spend so
        // far is what the agent's spend adds to.
        if let Some(budget) = saved_budget {
            self.enclosing_budgets.push(super::EnclosingBudget { budget, spent_before: saved_used });
        }
        self.cost_budget = agent.cost_budget;
        self.cost_used = super::Decimal::ZERO;
        let flow = self.eval_block(&agent.body).await;
        // What streaming agents it called spent so far is this agent's.
        self.fold_opened_streams(agent.span)?;
        let spent = self.cost_used;
        self.enclosing_budgets.truncate(saved_enclosing);
        self.cost_budget = saved_budget;
        self.cost_used = super::add_spend(saved_used, spent, agent.span)?;
        // The innermost agent an error arose in owns its span.
        let flow = flow.map_err(|mut error| {
            error.agent.get_or_insert(agent.id);
            error
        });
        match flow? {
            Flow::Return(v) => Ok(v),
            Flow::Normal => Ok(Value::Nothing),
            Flow::Break | Flow::Continue => Err(InterpError::new(
                InterpErrorKind::Other("loop control flow escaped its enclosing loop".into()),
                agent.span,
            )),
        }
    }

    async fn spawn_stream_agent(&mut self, agent: &'ir IrAgent) -> Result<Value, InterpError> {
        self.spawn_stream_body(agent.body.clone(), agent.cost_budget, agent.span)
    }

    /// Run `body` as the producer of a stream, as a streaming agent's or a
    /// streaming mock's body runs: each `yield` sends an item, a returned
    /// stream is forwarded, and the body is held to `cost_budget` and to
    /// every budget open here.
    pub(super) fn spawn_stream_body(
        &mut self,
        body: IrBlock,
        cost_budget: Option<super::Decimal>,
        span: Span,
    ) -> Result<Value, InterpError> {
        let (sender, stream) =
            StreamValue::channel(super::effect_compose::default_stream_backpressure());
        let ir = self.ir.clone();
        let runtime = self.runtime.clone();
        let env = self.env.clone();
        let local_names = self.local_names.clone();
        let mocks_enabled = !self.mock_tools.is_empty();
        // The body is part of its caller's call tree (NS-6b-3): it runs
        // inside every budget open here, at what was spent under each when
        // the stream was opened, and inside its own `@budget`; what it
        // spends is added to a count its caller folds in.
        let enclosing = self.budgets_for_callee();
        let spend: super::StreamSpend = Arc::new(std::sync::Mutex::new(super::Decimal::ZERO));
        self.opened_streams.push(spend.clone());
        let risk = corvid_runtime::approvals::declared_risk();
        stream.spawn_producer(async move {
            let mut sub = Interpreter::new(&ir, &runtime);
            if mocks_enabled {
                sub = sub.with_mocks();
            }
            sub.env = env;
            sub.local_names = local_names;
            sub.stream_sender = Some(sender);
            sub.stream_cost_budget = cost_budget;
            sub.enclosing_budgets = enclosing;
            sub.cost_budget = cost_budget;
            sub.stream_spend_sink = Some(spend);
            let outcome = corvid_runtime::approvals::with_declared_risk(risk, sub.eval_block(&body)).await;
            let maybe_sender = sub.stream_sender.take();
            match outcome {
                // `return <stream>` from a Stream-returning agent
                // FORWARDS the returned stream's chunks — discarding
                // the return value (the pre-50d behavior) silently
                // produced an EMPTY stream for the most natural
                // program shape: `agent main() -> Stream<String>:
                // return tell(...)`.
                Ok(Flow::Return(Value::Stream(inner))) => {
                    if let Some(sender) = maybe_sender {
                        loop {
                            match inner.next_chunk().await {
                                Some(Ok(chunk)) => {
                                    if !sender.send_chunk(Ok(chunk)).await {
                                        break;
                                    }
                                }
                                Some(Err(err)) => {
                                    let _ = sender.send_chunk(Err(err)).await;
                                    break;
                                }
                                None => break,
                            }
                        }
                    }
                }
                // A non-stream return becomes the stream's single
                // final chunk (the checker constrains what can get
                // here; Nothing stays an empty close).
                Ok(Flow::Return(value)) if !matches!(value, Value::Nothing) => {
                    if let Some(sender) = maybe_sender {
                        let _ = sender
                            .send_chunk(Ok(StreamChunk::new(value)))
                            .await;
                    }
                }
                Ok(Flow::Normal) | Ok(Flow::Return(_)) => {}
                Ok(Flow::Break) | Ok(Flow::Continue) => {
                    if let Some(sender) = maybe_sender {
                        let _ = sender
                            .send(Err(InterpError::new(
                                InterpErrorKind::Other(
                                    "loop control flow escaped its enclosing loop".into(),
                                ),
                                span,
                            )))
                            .await;
                    }
                }
                Err(err) => {
                    if let Some(sender) = maybe_sender {
                        let _ = sender.send(Err(err)).await;
                    }
                }
            }
        });
        Ok(Value::Stream(stream))
    }

    pub(super) async fn singleton_stream(
        &self,
        chunk: StreamChunk,
        backpressure: BackpressurePolicy,
    ) -> Result<Value, InterpError> {
        let (sender, stream) = StreamValue::channel(backpressure);
        let _ = sender.send_chunk(Ok(chunk)).await;
        Ok(Value::Stream(stream))
    }

    pub(super) async fn singleton_stream_error(
        &self,
        err: InterpError,
        backpressure: BackpressurePolicy,
    ) -> Result<Value, InterpError> {
        let (sender, stream) = StreamValue::channel(backpressure);
        let _ = sender.send_chunk(Err(err)).await;
        Ok(Value::Stream(stream))
    }

    pub(super) fn prepend_stream_chunk(&self, first: StreamChunk, stream: StreamValue) -> Value {
        let backpressure = stream.backpressure().clone();
        let (sender, combined) = StreamValue::channel(backpressure);
        combined.spawn_producer(async move {
            if !sender.send_chunk(Ok(first)).await {
                return;
            }
            while let Some(item) = stream.next_chunk().await {
                if !sender.send_chunk(item).await {
                    break;
                }
            }
        });
        Value::Stream(combined)
    }

    fn chunk_for_expr(&self, expr: &IrExpr, value: Value) -> StreamChunk {
        if let IrExprKind::Local { local_id, .. } = &expr.kind {
            if let Some(chunk) = self.stream_locals.get(local_id) {
                return StreamChunk {
                    value,
                    cost: chunk.cost,
                    confidence: chunk.confidence,
                    tokens: chunk.tokens,
                };
            }
        }
        StreamChunk::new(value)
    }

    fn stream_limit_violation(&self, chunk: &StreamChunk, span: Span) -> Option<InterpError> {
        let budget = self.stream_cost_budget?;
        let used = super::add_spend(self.stream_cost_used, chunk.cost, span);
        match used {
            Err(error) => Some(error),
            Ok(used) if used > budget => Some(InterpError::new(
                InterpErrorKind::BudgetExceeded { budget: budget.to_float(), used: used.to_float() },
                span,
            )),
            Ok(_) => None,
        }
    }

    /// Charges `cost` to this agent and every budget it runs inside. A
    /// budget covers its whole call tree, so the first budget, outermost
    /// first, that the spend would pass stops the run, naming that budget
    /// and the spend under it.
    ///
    /// Exact (exact money EM-1): the comparison is of exact amounts, so a
    /// budget is spent to the cent, never stopped early or passed by a
    /// float's rounding.
    pub(super) fn charge_cost(&mut self, cost: super::Decimal, span: Span) -> Result<(), InterpError> {
        self.fold_opened_streams(span)?;
        let used = super::add_spend(self.cost_used, cost, span)?;
        let exceeded = |budget: super::Decimal, used: super::Decimal| {
            InterpError::new(InterpErrorKind::BudgetExceeded { budget: budget.to_float(), used: used.to_float() }, span)
        };
        for enclosing in &self.enclosing_budgets {
            let total = super::add_spend(enclosing.spent_before, used, span)?;
            if total > enclosing.budget {
                return Err(exceeded(enclosing.budget, total));
            }
        }
        if let Some(budget) = self.cost_budget {
            if used > budget {
                return Err(exceeded(budget, used));
            }
        }
        self.cost_used = used;
        self.add_to_stream_sink(cost);
        Ok(())
    }

    /// Folds what the streaming agents this agent called have spent since
    /// the last fold into `cost_used` (NS-6b-3).
    pub(super) fn fold_opened_streams(&mut self, span: Span) -> Result<(), InterpError> {
        for spend in &self.opened_streams {
            let taken = std::mem::replace(&mut *spend.lock().unwrap_or_else(|poisoned| poisoned.into_inner()), super::Decimal::ZERO);
            self.cost_used = super::add_spend(self.cost_used, taken, span)?;
        }
        Ok(())
    }

    /// When this interpreter runs a streaming agent's body, adds `cost` to
    /// the count its caller folds in.
    pub(super) fn add_to_stream_sink(&self, cost: super::Decimal) {
        if cost.is_zero() {
            return;
        }
        if let Some(sink) = &self.stream_spend_sink {
            let mut total = sink.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            *total = total.checked_add(&cost).unwrap_or(*total);
        }
    }

    /// Refuses a call to `model` before it is sent when a budget is open and
    /// the model bills per token with no price (model prices MP-2), through
    /// the runtime's one rule, so both tiers refuse the same calls. `moves`
    /// says whether a failed call can move to another model, which a
    /// stream's and a batch's cannot.
    pub(super) fn require_price_under_budget(&self, model: &str, moves: bool, span: Span) -> Result<(), InterpError> {
        if self.budget_left().is_none() {
            return Ok(());
        }
        self.runtime
            .require_billed_price(model, moves)
            .map_err(|error| InterpError::new(InterpErrorKind::Runtime(error), span))
    }

    /// The least that any budget this agent runs under has left, or `None`
    /// when none applies.
    /// A remainder past an exact amount counts as nothing left.
    pub(super) fn budget_left(&self) -> Option<super::Decimal> {
        let left = |budget: super::Decimal, spent: &[super::Decimal]| {
            spent
                .iter()
                .try_fold(budget, |left, spent| left.checked_sub(spent))
                .unwrap_or(super::Decimal::ZERO)
        };
        let own = self.cost_budget.map(|budget| left(budget, &[self.cost_used]));
        self.enclosing_budgets
            .iter()
            .map(|enclosing| left(enclosing.budget, &[enclosing.spent_before, self.cost_used]))
            .chain(own)
            .min()
    }

    /// The budgets an agent called from here runs inside: each that encloses
    /// this one, and this agent's own, each with the spend under it so far.
    pub(super) fn budgets_for_callee(&self) -> Vec<super::EnclosingBudget> {
        let mut budgets: Vec<super::EnclosingBudget> = self
            .enclosing_budgets
            .iter()
            .map(|enclosing| super::EnclosingBudget {
                budget: enclosing.budget,
                // Saturates only past ten billion dollars at full scale, which
                // the next charge refuses before anything is sent.
                spent_before: enclosing.spent_before.checked_add(&self.cost_used).unwrap_or(enclosing.budget),
            })
            .collect();
        if let Some(budget) = self.cost_budget {
            budgets.push(super::EnclosingBudget { budget, spent_before: self.cost_used });
        }
        budgets
    }

    /// Every block a program enters is polled with room on the stack for
    /// its nesting, whatever thread runs it (`stack_room`).
    pub(super) fn eval_block<'a>(
        &'a mut self,
        block: &'ir IrBlock,
    ) -> WithStackRoom<'a, Result<Flow, InterpError>> {
        WithStackRoom(Box::pin(async move {
            let depth = self.env.approval_depth();
            let mut flow = Ok(Flow::Normal);
            for stmt in &block.stmts {
                flow = match super::out_of_time::between_steps(self.runtime, block.span).await {
                    Ok(()) => self.eval_stmt(stmt).await,
                    Err(stopped) => Err(stopped),
                };
                if !matches!(flow, Ok(Flow::Normal)) {
                    break;
                }
            }
            self.env.leave_approval_scope(depth);
            flow
        }))
    }

    /// `for n in range(start, end)`, counted with no list
    /// (`corvid_ir::counted_range`). A method of its own, boxed, so its
    /// state does not add to every statement's: a run that nests deeply
    /// keeps the stack it had.
    #[async_recursion]
    async fn eval_counted_for(
        &mut self,
        var_local: corvid_resolve::LocalId,
        start: &'ir IrExpr,
        end: &'ir IrExpr,
        body: &'ir IrBlock,
        span: Span,
    ) -> Result<Flow, InterpError> {
        let start = match self.eval_expr(start).await?.into_value() {
            Ok(v) => require_int(&v, start.span)?,
            Err(v) => return Ok(Flow::Return(v)),
        };
        let end = match self.eval_expr(end).await?.into_value() {
            Ok(v) => require_int(&v, end.span)?,
            Err(v) => return Ok(Flow::Return(v)),
        };
        self.stream_locals.remove(&var_local);
        for n in start..end {
            self.spend_round(span)?;
            self.env.bind(var_local, Value::Int(n));
            match self.eval_block(body).await? {
                Flow::Normal | Flow::Continue => continue,
                Flow::Break => return Ok(Flow::Normal),
                Flow::Return(v) => return Ok(Flow::Return(v)),
            }
        }
        Ok(Flow::Normal)
    }

    fn eval_stmt<'a>(&'a mut self, stmt: &'ir IrStmt) -> futures::future::BoxFuture<'a, Result<Flow, InterpError>> {
        boxed_arms! { stmt =>
            IrStmt::Let {
                local_id,
                name,
                value,
                ..
            } => {
                if self.should_yield_statement() {
                    self.maybe_yield(StepEvent::BeforeStatement {
                        kind: StmtKind::Let { name: name.clone() },
                        span: value.span,
                        env: self.env_snapshot(),
                    })
                    .await?;
                }
                let v = match self.eval_expr(value).await?.into_value() {
                    Ok(v) => v,
                    Err(v) => return Ok(Flow::Return(v)),
                };
                if let Some(check) = &mut self.test_fallbacks {
                    check.bind(*local_id, value);
                }
                self.env.bind(*local_id, v);
                self.local_names.insert(*local_id, name.clone());
                if let IrExprKind::Local {
                    local_id: source_local,
                    ..
                } = &value.kind
                {
                    if let Some(chunk) = self.stream_locals.get(source_local).cloned() {
                        self.stream_locals.insert(
                            *local_id,
                            StreamChunk {
                                value: self.env.lookup(*local_id).unwrap_or(Value::Nothing),
                                ..chunk
                            },
                        );
                    } else {
                        self.stream_locals.remove(local_id);
                    }
                } else {
                    self.stream_locals.remove(local_id);
                }
                Ok(Flow::Normal)
            },
            IrStmt::Return { value, status, .. } => {
                let v = match value {
                    Some(e) => match self.eval_expr(e).await?.into_value() {
                        Ok(v) | Err(v) => v,
                    },
                    None => Value::Nothing,
                };
                // The page is evaluated once, then the refusal it is sent
                // with is kept beside it for the server that answers.
                if status.is_some() {
                    self.page_status = *status;
                }
                if let (Some(check), Some(expr)) = (&mut self.test_fallbacks, value) {
                    check.returning(expr);
                }
                Ok(Flow::Return(v))
            },
            IrStmt::Yield { value, span } => {
                let yielded = match self.eval_expr(value).await?.into_value() {
                    Ok(v) | Err(v) => v,
                };
                let Some(sender) = self.stream_sender.as_ref() else {
                    return Err(InterpError::new(
                        InterpErrorKind::NotImplemented("stream yield statements".into()),
                        *span,
                    ));
                };
                let chunk = self.chunk_for_expr(value, yielded);
                if let Some(err) = self.stream_limit_violation(&chunk, *span) {
                    let _ = sender.send_chunk(Err(err)).await;
                    return Ok(Flow::Return(Value::Nothing));
                }
                if let Ok(spent) = super::add_spend(self.stream_cost_used, chunk.cost, *span) {
                    self.stream_cost_used = spent;
                }
                // A relayed chunk's carried cost is spent by this body too.
                self.add_to_stream_sink(chunk.cost);
                if !sender.send_chunk(Ok(chunk)).await {
                    return Ok(Flow::Return(Value::Nothing));
                }
                Ok(Flow::Normal)
            },
            IrStmt::If {
                cond,
                then_block,
                else_block,
                ..
            } => {
                let c = match self.eval_expr(cond).await?.into_value() {
                    Ok(v) => v,
                    Err(v) => return Ok(Flow::Return(v)),
                };
                // D2 Provenance Propagation: `require_bool` strips
                // `Value::Grounded` so a grounded-Bool condition picks
                // the right branch. Centralised in the helper rather
                // than duplicated here.
                let take_then = require_bool(&c, cond.span, "`if` condition")?;
                if take_then {
                    self.eval_block(then_block).await
                } else if let Some(eb) = else_block {
                    self.eval_block(eb).await
                } else {
                    Ok(Flow::Normal)
                }
            },
            IrStmt::For {
                var_local,
                iter,
                body,
                span,
                ..
            } => {
                // `for n in range(start, end)` counts, holding no list, as a
                // built program counts it (`corvid_ir::counted_range`).
                if let Some((start, end)) = corvid_ir::counted_range(iter) {
                    return self.eval_counted_for(*var_local, start, end, body, *span).await;
                }
                let iter_val = match self.eval_expr(iter).await?.into_value() {
                    Ok(v) => v,
                    Err(v) => return Ok(Flow::Return(v)),
                };
                // A grounded list or text is walked as the value inside
                // it, and each item is given its sources: the checker
                // types the item `Grounded<T>`, and nothing but a source
                // may make one.
                let (iter_val, grounding) = match iter_val {
                    Value::Grounded(grounded) => (grounded.inner.get(), Some((grounded.provenance.clone(), grounded.confidence))),
                    plain => (plain, None),
                };
                let ground = |item: Value| match (&grounding, item) {
                    (Some(_), item @ Value::Grounded(_)) | (None, item) => item,
                    (Some((provenance, confidence)), item) => {
                        Value::Grounded(crate::value::GroundedValue::with_confidence(item, provenance.clone(), *confidence))
                    }
                };
                match iter_val {
                    Value::List(items) => {
                        self.stream_locals.remove(var_local);
                        for item in items.iter_cloned() {
                            self.spend_round(*span)?;
                            self.env.bind(*var_local, ground(item));
                            match self.eval_block(body).await? {
                                Flow::Normal | Flow::Continue => continue,
                                Flow::Break => return Ok(Flow::Normal),
                                Flow::Return(v) => return Ok(Flow::Return(v)),
                            }
                        }
                    }
                    Value::String(s) => {
                        self.stream_locals.remove(var_local);
                        for item in s.chars().map(|c| Value::String(Arc::from(c.to_string()))) {
                            self.spend_round(*span)?;
                            self.env.bind(*var_local, ground(item));
                            match self.eval_block(body).await? {
                                Flow::Normal | Flow::Continue => continue,
                                Flow::Break => return Ok(Flow::Normal),
                                Flow::Return(v) => return Ok(Flow::Return(v)),
                            }
                        }
                    }
                    Value::Stream(stream) => {
                        while let Some(item) = stream.next_chunk().await {
                            let chunk = item?;
                            self.env.bind(*var_local, chunk.value.clone());
                            self.stream_locals.insert(*var_local, chunk);
                            match self.eval_block(body).await? {
                                Flow::Normal | Flow::Continue => continue,
                                Flow::Break => return Ok(Flow::Normal),
                                Flow::Return(v) => return Ok(Flow::Return(v)),
                            }
                        }
                        self.stream_locals.remove(var_local);
                    }
                    other => {
                        return Err(InterpError::new(
                            InterpErrorKind::TypeMismatch {
                                expected: "List, Stream, or String".into(),
                                got: other.type_name(),
                            },
                            *span,
                        ));
                    }
                }
                Ok(Flow::Normal)
            },
            // `parallel:` block (slice 46e): every arm's call runs
            // CONCURRENTLY on its own sub-interpreter (cloned env —
            // shared cells stay shared per the reference-semantics
            // model) with a BUFFERED per-arm tracer. At the join:
            // buffers flush in ARM ORDER (the recorded trace is
            // indistinguishable from sequential arm-order
            // execution, so replay works unchanged and replays
            // arms sequentially), costs charge to the parent
            // budget in arm order, then the error rule fires
            // (first failed arm BY INDEX — deterministic), then
            // arm names bind.
            IrStmt::Parallel { arms, span } => {
                let jobs = arms
                    .iter()
                    .map(|arm| super::parallel_arms::Arm { name: arm.name.clone(), expr: &arm.call, env: self.env.clone() })
                    .collect();
                let results = self.run_arms(corvid_runtime::parallel_group::GroupForm::Block, jobs, None, *span).await?;
                // 4. Outcome rule in ARM ORDER: the first arm (lowest
                //    index) that errored or propagated wins; a cancelled
                //    arm is the scheduler's own sentinel and is skipped
                //    (it never surfaces as the block's result). If every
                //    arm completed, bind each arm's value.
                let mut binds: Vec<(corvid_resolve::LocalId, Value)> = Vec::new();
                for (arm, outcome) in arms.iter().zip(results) {
                    match outcome {
                        Ok(flow) => match flow.into_value() {
                            Ok(v) => binds.push((arm.local_id, v)),
                            Err(v) => return Ok(Flow::Return(v)),
                        },
                        Err(e) if e.kind.is_stop() => {
                            // Cancelled — skip; a sibling's real error
                            // will surface below or has a lower index.
                        }
                        Err(e) => return Err(e),
                    }
                }
                for (local_id, value) in binds {
                    self.env.bind(local_id, value);
                }
                Ok(Flow::Normal)
            },
            // Destructuring binding: evaluate the value once, then bind
            // each name to its path of field reads, the same typed
            // `bindings` native code reads. A read is `value.field`
            // (`read_field`), so a field of a grounded record is bound
            // grounded by the record's sources, as a field read is. Every
            // read is made before any name is bound, so a name that is
            // also read on a later path is not overwritten first. The
            // checker holds the pattern to names, `_`, `name @ pattern`
            // and record patterns of those, and checks every field, so a
            // read here cannot fail on a program that checked.
            IrStmt::Destructure { value, bindings, span } => {
                let v = match self.eval_expr(value).await?.into_value() {
                    Ok(v) => v,
                    Err(v) => return Ok(Flow::Return(v)),
                };
                let mut bound = Vec::with_capacity(bindings.len());
                for binding in bindings {
                    let mut part = v.clone();
                    for step in &binding.path {
                        part = super::read_field(part, &step.field, *span)?;
                    }
                    bound.push((binding, part));
                }
                // Each name is bound as `name = value.path` binds it.
                for (binding, part) in bound {
                    self.env.bind(binding.local_id, part);
                    self.local_names.insert(binding.local_id, binding.name.clone());
                    self.stream_locals.remove(&binding.local_id);
                }
                Ok(Flow::Normal)
            },
            // `while cond:` (slice 45k) — re-evaluate the condition
            // before every iteration; a non-Bool condition traps
            // (the checker only lets Bool/Unknown through).
            IrStmt::Atomic { database, body, span } => self.eval_atomic(database.as_ref(), body, *span).await,
            IrStmt::While { cond, body, span } => {
                loop {
                    let cond_val = match self.eval_expr(cond).await?.into_value() {
                        Ok(v) => v,
                        Err(v) => return Ok(Flow::Return(v)),
                    };
                    let keep_going = match cond_val {
                        Value::Bool(b) => b,
                        Value::Grounded(g) => match g.inner.get() {
                            Value::Bool(b) => b,
                            other => {
                                return Err(InterpError::new(
                                    InterpErrorKind::TypeMismatch {
                                        expected: "Bool".into(),
                                        got: other.type_name(),
                                    },
                                    *span,
                                ));
                            }
                        },
                        other => {
                            return Err(InterpError::new(
                                InterpErrorKind::TypeMismatch {
                                    expected: "Bool".into(),
                                    got: other.type_name(),
                                },
                                *span,
                            ));
                        }
                    };
                    if !keep_going {
                        break;
                    }
                    self.spend_round(*span)?;
                    match self.eval_block(body).await? {
                        Flow::Normal | Flow::Continue => continue,
                        Flow::Break => break,
                        Flow::Return(v) => return Ok(Flow::Return(v)),
                    }
                }
                Ok(Flow::Normal)
            },
            IrStmt::Approve { label, args, by, span } => {
                let mut json_args = Vec::with_capacity(args.len());
                for a in args {
                    let v = match self.eval_expr(a).await?.into_value() {
                        Ok(v) => v,
                        Err(v) => return Ok(Flow::Return(v)),
                    };
                    // Recorded and shown to the approver in the public form,
                    // by the argument's type, a `Secret` as `<redacted>`.
                    json_args.push(super::tool_json::recorded_value_json(&v, &a.ty, &self.types_by_id));
                }

                if self.should_yield_boundary() {
                    let action = self
                        .maybe_yield(StepEvent::BeforeApproval {
                            label: label.clone(),
                            args: json_args.clone(),
                            confidence_gate: None,
                            span: *span,
                            env: self.env_snapshot(),
                        })
                        .await?;

                    match action {
                        StepAction::Approve => {
                            self.env.record_python_approval(label, json_args);
                            if self.should_yield_boundary() {
                                self.maybe_yield(StepEvent::AfterApproval {
                                    label: label.clone(),
                                    approved: true,
                                    span: *span,
                                })
                                .await?;
                            }
                            return Ok(Flow::Normal);
                        }
                        StepAction::Deny => {
                            if self.should_yield_boundary() {
                                self.maybe_yield(StepEvent::AfterApproval {
                                    label: label.clone(),
                                    approved: false,
                                    span: *span,
                                })
                                .await?;
                            }
                            return Err(InterpError::new(
                                InterpErrorKind::Runtime(
                                    corvid_runtime::RuntimeError::ApprovalDenied {
                                        action: label.clone(),
                                    },
                                ),
                                *span,
                            ));
                        }
                        _ => {}
                    }
                }

                let reviewed = label.starts_with("python:").then(|| json_args.clone());
                let result = self.runtime.approval_gate_by(label, json_args, by.as_deref()).await;
                let approved = result.is_ok();

                if self.should_yield_boundary() {
                    self.maybe_yield(StepEvent::AfterApproval {
                        label: label.clone(),
                        approved,
                        span: *span,
                    })
                    .await?;
                }

                result.map_err(|e| InterpError::new(InterpErrorKind::Runtime(e), *span))?;
                if let Some(args) = reviewed {
                    self.env.record_python_approval(label, args);
                }
                Ok(Flow::Normal)
            },
            IrStmt::Expr { expr, .. } => {
                if let Err(v) = self.eval_expr(expr).await?.into_value() {
                    return Ok(Flow::Return(v));
                }
                Ok(Flow::Normal)
            },
            // Place assignment (45b): `x.field = v`, `xs[i] = v`,
            // compound `op=`. Reference semantics: structs and lists
            // are shared heap cells, so mutation through one binding
            // is visible through every alias. Evaluation order: path
            // index expressions left-to-right, then the value, then
            // the store. The compound operator reads the current slot
            // exactly once and reuses the checked `eval_binop`.
            IrStmt::Assign {
                local_id,
                name,
                path,
                op,
                value,
                span,
                ..
            } => {
                let mut idx_values: Vec<Option<Value>> = Vec::with_capacity(path.len());
                for seg in path {
                    match seg {
                        IrPathSeg::Index(idx_expr) => {
                            let v = match self.eval_expr(idx_expr).await?.into_value() {
                                Ok(v) => v,
                                Err(v) => return Ok(Flow::Return(v)),
                            };
                            // A grounded index or key chooses the slot; the
                            // slot is found by the value inside it, as a read
                            // finds it. What is stored is not grounded by it.
                            let v = match v {
                                Value::Grounded(chose) => chose.inner.get(),
                                plain => plain,
                            };
                            idx_values.push(Some(v));
                        }
                        IrPathSeg::Field(_) => idx_values.push(None),
                    }
                }
                let rhs = match self.eval_expr(value).await?.into_value() {
                    Ok(v) => v,
                    Err(v) => return Ok(Flow::Return(v)),
                };

                let root = self.env.lookup(*local_id).ok_or_else(|| {
                    InterpError::new(
                        InterpErrorKind::TypeMismatch {
                            expected: format!("a bound local `{name}`"),
                            got: "an unbound local".into(),
                        },
                        *span,
                    )
                })?;
                if let Some(check) = &mut self.test_fallbacks {
                    check.forget(*local_id);
                }

                if path.is_empty() {
                    // Plain `x = v` lowers to IrStmt::Let; reaching
                    // here with an empty path is compound rebind
                    // (`x += v`).
                    let new_v = match op {
                        Some(op) => eval_binop(*op, root, rhs, *span, false)?,
                        None => rhs,
                    };
                    self.env.bind(*local_id, new_v);
                    self.stream_locals.remove(local_id);
                    return Ok(Flow::Normal);
                }

                // Walk to the container that owns the FINAL segment.
                let mut cur = root;
                for (seg, idx_v) in path[..path.len() - 1]
                    .iter()
                    .zip(idx_values[..path.len() - 1].iter())
                {
                    cur = assign_path_read(cur, seg, idx_v, *span)?;
                }

                let last_seg = path.last().expect("non-empty path");
                let last_idx = idx_values.last().expect("non-empty path");
                match (last_seg, cur) {
                    (IrPathSeg::Field(field), Value::Struct(sv)) => {
                        let new_v = match op {
                            Some(op) => {
                                let current = sv.get_field(field).ok_or_else(|| {
                                    InterpError::new(
                                        InterpErrorKind::UnknownField {
                                            struct_name: sv.type_name().to_string(),
                                            field: field.clone(),
                                        },
                                        *span,
                                    )
                                })?;
                                eval_binop(*op, current, rhs, *span, false)?
                            }
                            None => rhs,
                        };
                        if let Some(declared) = self
                            .types_by_id
                            .get(&sv.type_id())
                            .and_then(|record| record.fields.iter().find(|f| f.name == *field))
                        {
                            self.hold_field(sv.type_name(), declared, &new_v, *span).await?;
                        }
                        sv.set_field(field.clone(), new_v);
                    }
                    // Map store (45g): m[k] = v inserts or updates;
                    // compound (m[k] += v) reads the current value or
                    // traps when the key is missing.
                    (IrPathSeg::Index(_), Value::Map(mv)) => {
                        let key = last_idx
                            .as_ref()
                            .expect("index segment has a value")
                            .clone();
                        let new_v = match op {
                            Some(op) => {
                                let current = mv.get_by_key(&key).ok_or_else(|| {
                                    InterpError::new(InterpErrorKind::MissingMapKey { key: key.to_string() }, *span)
                                })?;
                                eval_binop(*op, current, rhs, *span, false)?
                            }
                            None => rhs,
                        };
                        mv.insert_or_update(key, new_v);
                    }
                    (IrPathSeg::Index(_), Value::List(lv)) => {
                        let idx = match last_idx.as_ref().expect("index segment has a value") {
                            Value::Int(i) => *i,
                            other => {
                                return Err(InterpError::new(
                                    InterpErrorKind::TypeMismatch {
                                        expected: "Int".into(),
                                        got: other.type_name(),
                                    },
                                    *span,
                                ))
                            }
                        };
                        let len = lv.len();
                        if idx < 0 || (idx as usize) >= len {
                            return Err(InterpError::new(
                                InterpErrorKind::IndexOutOfBounds { len, index: idx },
                                *span,
                            ));
                        }
                        let new_v = match op {
                            Some(op) => {
                                let current =
                                    lv.get(idx as usize).expect("bounds checked above");
                                eval_binop(*op, current, rhs, *span, false)?
                            }
                            None => rhs,
                        };
                        lv.set(idx as usize, new_v);
                    }
                    (IrPathSeg::Field(_), other) => {
                        return Err(InterpError::new(
                            InterpErrorKind::TypeMismatch {
                                expected: "a struct value".into(),
                                got: other.type_name(),
                            },
                            *span,
                        ))
                    }
                    (IrPathSeg::Index(_), other) => {
                        return Err(InterpError::new(
                            InterpErrorKind::TypeMismatch {
                                expected: "List".into(),
                                got: other.type_name(),
                            },
                            *span,
                        ))
                    }
                }
                Ok(Flow::Normal)
            },
            IrStmt::Break { .. } => Ok(Flow::Break),
            IrStmt::Continue { .. } => Ok(Flow::Continue),
            IrStmt::Pass { .. } => Ok(Flow::Normal),
            IrStmt::Dup { .. } | IrStmt::Drop { .. } => Ok(Flow::Normal),
        }
    }
}


/// Read one step of a place-assignment path (slice 45b): `.field` on a
/// struct or `[idx]` on a list. Mirrors the read-path errors of
/// `FieldAccess` / `Index` expression evaluation.
fn assign_path_read(
    cur: Value,
    seg: &IrPathSeg,
    idx_v: &Option<Value>,
    span: corvid_ast::Span,
) -> Result<Value, InterpError> {
    match (seg, cur) {
        (IrPathSeg::Field(field), Value::Struct(sv)) => {
            sv.get_field(field).ok_or_else(|| {
                InterpError::new(
                    InterpErrorKind::UnknownField {
                        struct_name: sv.type_name().to_string(),
                        field: field.clone(),
                    },
                    span,
                )
            })
        }
        (IrPathSeg::Index(_), Value::Map(mv)) => {
            let key = idx_v.as_ref().expect("index segment has a value");
            mv.get_by_key(key).ok_or_else(|| {
                InterpError::new(InterpErrorKind::MissingMapKey { key: key.to_string() }, span)
            })
        }
        (IrPathSeg::Index(_), Value::List(lv)) => {
            let idx = match idx_v.as_ref().expect("index segment has a value") {
                Value::Int(i) => *i,
                other => {
                    return Err(InterpError::new(
                        InterpErrorKind::TypeMismatch {
                            expected: "Int".into(),
                            got: other.type_name(),
                        },
                        span,
                    ))
                }
            };
            let len = lv.len();
            if idx < 0 || (idx as usize) >= len {
                return Err(InterpError::new(
                    InterpErrorKind::IndexOutOfBounds { len, index: idx },
                    span,
                ));
            }
            Ok(lv.get(idx as usize).expect("bounds checked above"))
        }
        (IrPathSeg::Field(_), other) => Err(InterpError::new(
            InterpErrorKind::TypeMismatch {
                expected: "a struct value".into(),
                got: other.type_name(),
            },
            span,
        )),
        (IrPathSeg::Index(_), other) => Err(InterpError::new(
            InterpErrorKind::TypeMismatch {
                expected: "List".into(),
                got: other.type_name(),
            },
            span,
        )),
    }
}
