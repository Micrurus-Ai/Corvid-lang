//! Running several arms at once: the arms of a `parallel:` block, and the
//! items of a fan-out (`parallel for`), at most a limit at a time.
//!
//! Each arm runs in its own sub-interpreter with a buffered trace. The
//! buffers are flushed in arm order at the join, so a trace reads the same
//! whatever order the arms finished in. Each arm's actual cost is charged
//! in arm order. A real failure in one arm cancels the others at their
//! next tool dispatch, unless an arm has crossed a non-reversible step,
//! which then runs to completion (slice 52d-2). Replay runs the arms one
//! after another, in arm order, and reproduces a recorded cancellation at
//! its recorded dispatch (slice 52d-3).
//!
//! The rules themselves (the gate each arm asks at every tool call, when
//! a failure cancels the rest, and the records) are
//! `corvid_runtime::parallel_group`'s, shared with native code. This file
//! is the interpreter's scheduler: futures, at most `limit` at a time.

use super::{ExprFlow, Interpreter};
use crate::env::Env;
use crate::errors::{InterpError, InterpErrorKind};
use corvid_ast::Span;
use corvid_ir::IrExpr;
use corvid_runtime::parallel_group::{ArmGroup, ArmOutcome, ArmPlan, GroupForm, StopCause};

/// One arm: its name in the trace, what it evaluates, and the locals it
/// sees.
pub(super) struct Arm<'e> {
    pub name: String,
    pub expr: &'e IrExpr,
    pub env: Env,
}

fn outcome_of(outcome: &Result<ExprFlow, InterpError>) -> ArmOutcome {
    match outcome {
        Ok(_) => ArmOutcome::Completed,
        Err(e) if e.kind.is_stop() => ArmOutcome::Cancelled,
        Err(_) => ArmOutcome::Errored,
    }
}

/// The stop for `cause`, defaulting to a sibling's failure: replay stops a
/// recorded-cancelled arm at its recorded call with no live cause.
fn stop(cause: Option<StopCause>, span: Span) -> InterpError {
    InterpError::new(InterpErrorKind::stopped(cause.unwrap_or(StopCause::SiblingFailed)), span)
}

impl<'ir> Interpreter<'ir> {
    /// The error this code stops with when its gate says stop: the run's
    /// person stopped it, or a sibling's failure cancelled its arm.
    pub(super) fn gate_stop(&self, span: Span) -> InterpError {
        stop(self.arm_gate.as_deref().and_then(corvid_runtime::parallel_group::ArmGate::stop_cause), span)
    }

    /// Runs `arms`, at most `limit` at a time (`None`: all at once), and
    /// returns each one's outcome, in arm order. After a real failure no
    /// further arm starts; one that never started is cancelled.
    /// A cancelled arm's outcome is a stop (`InterpErrorKind::is_stop`):
    /// `ParallelArmCancelled` for a sibling's failure, `StoppedByPerson`
    /// when the run's person stopped it;
    /// choosing the block's result from the outcomes is the caller's. When
    /// the arm this group runs inside was cancelled, so that no arm failed but
    /// some were cancelled, the whole group is: this returns that
    /// cancellation, and the caller never sees a partial result.
    pub(super) async fn run_arms<'e>(
        &mut self,
        form: GroupForm<'_>,
        arms: Vec<Arm<'e>>,
        limit: Option<usize>,
        span: Span,
    ) -> Result<Vec<Result<ExprFlow, InterpError>>, InterpError> {
        // Effect-aware scheduling (slice 52d-1): each arm's transitive
        // effect profile (worst-case cost, and whether every tool it
        // reaches is reversible) is recorded when the group starts.
        let arm_calls: Vec<&IrExpr> = arms.iter().map(|a| a.expr).collect();
        let (_, per_arm) = crate::parallel_profile::block_effect_profile(self.ir, &arm_calls);
        let plans: Vec<ArmPlan> = arms
            .iter()
            .zip(&per_arm)
            .map(|(arm, profile)| ArmPlan { name: arm.name.clone(), cost: profile.cost.to_float(), reversible: profile.reversible })
            .collect();
        let group = ArmGroup::schedule(self.runtime, form, limit, &plans, self.arm_gate.clone());

        let mut buffers = Vec::with_capacity(arms.len());
        let mut arm_runtimes = Vec::with_capacity(arms.len());
        for _ in &arms {
            let (tracer, buffer) = self.runtime.tracer().buffered();
            buffers.push(buffer);
            arm_runtimes.push(self.runtime.with_arm_tracer(tracer));
        }
        let ir = self.ir;

        let results: Vec<(Result<ExprFlow, InterpError>, super::Decimal)> = if self.runtime.is_replay_mode() {
            // REPLAY (slice 52d-3): run arms SEQUENTIALLY in arm
            // order so the substitution cursor consumes the
            // recorded buffers in the same order they were
            // flushed. Each arm's gate reproduces its recorded
            // terminal: a cancelled arm stops at exactly its recorded
            // dispatch count. Replay honors the trace, never live
            // timing, and (Substitute mode) never contacts a provider.
            let mocks = self.mock_tools.clone();
            let budgets = self.budgets_for_callee();
            let mut results = Vec::with_capacity(arms.len());
            for (i, (arm, arm_rt)) in arms.iter().zip(arm_runtimes.iter()).enumerate() {
                let mut sub = Interpreter::new(ir, arm_rt);
                sub.env = arm.env.clone();
                sub.call_depth = self.call_depth;
                sub.mock_tools = mocks.clone();
                sub.test_caller = self.test_caller;
                sub.waiting_on = std::sync::Arc::clone(&self.waiting_on);
                sub.enclosing_budgets = budgets.clone();
                sub.arm_gate = Some(group.gate(i));
                group.branch_started(arm_rt, i);
                let outcome = sub.eval_expr(arm.expr).await;
                group.branch_finished(arm_rt, i, outcome_of(&outcome), sub.cost_used.to_float());
                results.push((outcome, sub.cost_used));
            }
            results
        } else {
            // LIVE (slice 52d-2): on the first REAL error the group
            // cancels, and the reversible in-flight arms stop at their
            // next dispatch.
            // Each arm's future is built here and runs only once it is
            // polled, so at most `limit` are started at a time.
            let mut waiting = std::collections::VecDeque::new();
            for (i, (arm, arm_rt)) in arms.iter().zip(arm_runtimes.iter()).enumerate() {
                let env = arm.env.clone();
                let mocks = self.mock_tools.clone();
                let waiting_on = std::sync::Arc::clone(&self.waiting_on);
                let budgets = self.budgets_for_callee();
                let test_caller = self.test_caller;
                let gate = group.gate(i);
                let expr = arm.expr;
                let call_depth = self.call_depth;
                let group = &group;
                waiting.push_back(async move {
                    let mut sub = Interpreter::new(ir, arm_rt);
                    sub.env = env;
                    sub.call_depth = call_depth;
                    sub.mock_tools = mocks;
                    sub.test_caller = test_caller;
                    sub.waiting_on = waiting_on;
                    sub.enclosing_budgets = budgets.clone();
                    sub.arm_gate = Some(gate);
                    group.branch_started(arm_rt, i);
                    let outcome = sub.eval_expr(expr).await;
                    group.branch_finished(arm_rt, i, outcome_of(&outcome), sub.cost_used.to_float());
                    (i, outcome, sub.cost_used)
                });
            }
            let at_once = limit.unwrap_or(arms.len()).max(1);
            let mut tasks = futures::stream::FuturesUnordered::new();
            while tasks.len() < at_once {
                match waiting.pop_front() {
                    Some(task) => tasks.push(task),
                    None => break,
                }
            }
            let mut settled: Vec<Option<(Result<ExprFlow, InterpError>, super::Decimal)>> = (0..arms.len()).map(|_| None).collect();
            {
                use futures::stream::StreamExt;
                while let Some((i, outcome, cost)) = tasks.next().await {
                    group.settle(outcome_of(&outcome));
                    settled[i] = Some((outcome, cost));
                    if !group.cancelled() {
                        if let Some(task) = waiting.pop_front() {
                            tasks.push(task);
                        }
                    }
                }
            }
            // An arm that never started, because a failure came first, is
            // cancelled and cost nothing.
            settled
                .into_iter()
                .map(|s| s.unwrap_or_else(|| (Err(stop(group.stop_cause(), span)), super::Decimal::ZERO)))
                .collect()
        };

        // 1. Flush arm trace buffers IN ARM ORDER (a cancelled
        //    arm's buffer holds only the events it ran before
        //    stopping — its cancellation point).
        for buffer in &buffers {
            self.runtime.tracer().flush_buffer(buffer);
        }
        // 2. Charge each arm's ACTUAL cost in arm order —
        //    completed, errored, and partially-run cancelled arms
        //    all pay for what they actually did.
        for (_, cost) in &results {
            self.charge_cost(*cost, span)?;
        }
        // 3. Record per-arm outcomes (observability + the record
        //    52d-3 replay reproduces). A HostEvent, which replay
        //    classifies as metadata and skips.
        let outcomes: Vec<(ArmOutcome, f64)> = results.iter().map(|(outcome, cost)| (outcome_of(outcome), cost.to_float())).collect();
        let only: Vec<ArmOutcome> = outcomes.iter().map(|(outcome, _)| *outcome).collect();
        group.finish(self.runtime, &outcomes);
        if ArmGroup::was_cancelled(&only) {
            return Err(stop(group.stop_cause(), span));
        }
        Ok(results.into_iter().map(|(outcome, _)| outcome).collect())
    }
}
