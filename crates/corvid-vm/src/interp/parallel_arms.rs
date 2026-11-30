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

use super::{ExprFlow, Interpreter};
use crate::env::Env;
use crate::errors::{InterpError, InterpErrorKind};
use corvid_ast::Span;
use corvid_ir::IrExpr;
use corvid_runtime::{PARALLEL_BRANCH_FINISHED, PARALLEL_BRANCH_STARTED, PARALLEL_OUTCOMES, PARALLEL_SCHEDULED};
use std::sync::Arc;

/// One arm: its name in the trace, what it evaluates, and the locals it
/// sees.
pub(super) struct Arm<'e> {
    pub name: String,
    pub expr: &'e IrExpr,
    pub env: Env,
}

/// The source form the arms come from, as the trace and lineage name it.
pub(super) enum ArmGroup<'a> {
    /// A `parallel:` block: one arm per named call.
    Block,
    /// A fan-out, `parallel for <var> in ...`: one arm per item.
    FanOut { var: &'a str },
}

impl ArmGroup<'_> {
    fn form(&self) -> &'static str {
        match self {
            ArmGroup::Block => "block",
            ArmGroup::FanOut { .. } => "fan_out",
        }
    }

    /// The group's name in lineage: what the source says.
    fn label(&self) -> String {
        match self {
            ArmGroup::Block => "parallel".to_string(),
            ArmGroup::FanOut { var } => format!("parallel for {var}"),
        }
    }
}


fn outcome_tag(outcome: &Result<ExprFlow, InterpError>) -> &'static str {
    match outcome {
        Ok(_) => "completed",
        Err(e) if matches!(e.kind, InterpErrorKind::ParallelArmCancelled) => "cancelled",
        Err(_) => "errored",
    }
}

impl<'ir> Interpreter<'ir> {
    /// Records the end of arm `index`: how it ended and what it cost.
    fn record_branch_finished(&self, index: usize, name: &str, outcome: &Result<ExprFlow, InterpError>) {
        self.runtime.emit_host_event(
            PARALLEL_BRANCH_FINISHED,
            serde_json::json!({
                "index": index,
                "name": name,
                "outcome": outcome_tag(outcome),
                "cost": self.cost_used,
            }),
        );
    }

    /// Runs `arms`, at most `limit` at a time (`None`: all at once), and
    /// returns each one's outcome, in arm order. After a real failure no
    /// further arm starts; one that never started is cancelled.
    /// A cancelled arm's outcome is `InterpErrorKind::ParallelArmCancelled`;
    /// choosing the block's result from the outcomes is the caller's.
    pub(super) async fn run_arms<'e>(
        &mut self,
        group: ArmGroup<'_>,
        arms: Vec<Arm<'e>>,
        limit: Option<usize>,
        span: Span,
    ) -> Result<Vec<Result<ExprFlow, InterpError>>, InterpError> {
        // Effect-aware scheduling (slice 52d-1): compute each
        // arm's transitive effect profile (worst-case cost +
        // whether every tool it reaches is reversible) and the
        // block's combined profile, and record it as a
        // `parallel.scheduled` host event. Replay classifies
        // host events as dispatch metadata and skips them, so
        // this is observability only — no execution change. The
        // per-arm reversibility feeds the 52d-2 cancellation
        // rule.
        let arm_calls: Vec<&corvid_ir::IrExpr> = arms.iter().map(|a| a.expr).collect();
        let (combined, per_arm) = crate::parallel_profile::block_effect_profile(self.ir, &arm_calls);
        self.runtime.emit_host_event(
            PARALLEL_SCHEDULED,
            serde_json::json!({
                "form": group.form(),
                "label": group.label(),
                "limit": limit,
                "arm_count": arms.len(),
                "combined_cost": combined.cost,
                "combined_reversible": combined.reversible,
                "arms": arms
                    .iter()
                    .zip(per_arm.iter())
                    .map(|(arm, p)| serde_json::json!({
                        "name": arm.name,
                        "cost": p.cost,
                        "reversible": p.reversible,
                    }))
                    .collect::<Vec<_>>(),
            }),
        );

        let mut buffers = Vec::with_capacity(arms.len());
        let mut arm_runtimes = Vec::with_capacity(arms.len());
        for _ in &arms {
            let (tracer, buffer) = self.runtime.tracer().buffered();
            buffers.push(buffer);
            arm_runtimes.push(self.runtime.with_arm_tracer(tracer));
        }
        let ir = self.ir;
        // Reversibility-guarded fail-fast cancellation (slice
        // 52d-2): one shared `cancel` flag, one `crossed` flag
        // per arm. When an arm fails with a REAL error, the
        // scheduler sets `cancel`; every other arm checks it at
        // its next tool dispatch and stops cooperatively — unless
        // it has set its `crossed` flag (past a non-reversible
        // boundary), in which case it runs to completion.
        let crossed_flags: Vec<Arc<std::sync::atomic::AtomicBool>> =
            arms.iter().map(|_| Arc::new(std::sync::atomic::AtomicBool::new(false))).collect();
        // Per-arm tool-dispatch checkpoint counters (slice 52d-3):
        // live, the terminal value is recorded; replay compares
        // against it to reproduce a cancellation at its boundary.
        let count_flags: Vec<Arc<std::sync::atomic::AtomicUsize>> =
            arms.iter().map(|_| Arc::new(std::sync::atomic::AtomicUsize::new(0))).collect();

        let results: Vec<(Result<ExprFlow, InterpError>, f64)> = if self.runtime.is_replay_mode() {
            // REPLAY (slice 52d-3): run arms SEQUENTIALLY in arm
            // order so the substitution cursor consumes the
            // recorded buffers in the same order they were
            // flushed, and reproduce each arm's recorded terminal
            // — a cancelled arm stops at exactly its recorded
            // dispatch count. No live `cancel` flag, no
            // concurrency: replay honors the trace, never live
            // timing, and (Substitute mode) never contacts a
            // provider.
            let recorded = self.runtime.replay_next_parallel_outcomes();
            let mocks = self.mock_tools.clone();
            let budget = self.cost_budget.map(|b| b - self.cost_used);
            let mut results = Vec::with_capacity(arms.len());
            for (i, (arm, arm_rt)) in arms.iter().zip(arm_runtimes.iter()).enumerate() {
                let mut sub = Interpreter::new(ir, arm_rt);
                sub.env = arm.env.clone();
                sub.mock_tools = mocks.clone();
                sub.cost_budget = budget;
                sub.irreversible_crossed = Some(crossed_flags[i].clone());
                sub.dispatch_count = Some(count_flags[i].clone());
                // Cap a recorded-cancelled arm at its recorded
                // dispatch boundary. Completed/errored (and
                // shielded/irreversible) arms return `None` here
                // and run to their recorded terminal via
                // substitution.
                if let Some(rec) = &recorded {
                    sub.replay_cancel_after = rec.cancelled_arm_dispatch_count(i, &arm.name);
                }
                sub.runtime.emit_host_event(PARALLEL_BRANCH_STARTED, serde_json::json!({ "index": i, "name": arm.name }));
                let outcome = sub.eval_expr(arm.expr).await;
                sub.record_branch_finished(i, &arm.name, &outcome);
                results.push((outcome, sub.cost_used));
            }
            results
        } else {
            // LIVE (slice 52d-2): reversibility-guarded fail-fast
            // cancellation. One shared `cancel` flag; on the first
            // REAL error the scheduler sets it and the reversible
            // in-flight arms stop at their next dispatch.
            let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
            // Each arm's future is built here and runs only once it is
            // polled, so at most `limit` are started at a time.
            let mut waiting = std::collections::VecDeque::new();
            for (i, (arm, arm_rt)) in arms.iter().zip(arm_runtimes.iter()).enumerate() {
                let env = arm.env.clone();
                let mocks = self.mock_tools.clone();
                let budget = self.cost_budget.map(|b| b - self.cost_used);
                let arm_cancel = cancel.clone();
                let arm_crossed = crossed_flags[i].clone();
                let arm_count = count_flags[i].clone();
                let expr = arm.expr;
                let name = arm.name.as_str();
                waiting.push_back(async move {
                    let mut sub = Interpreter::new(ir, arm_rt);
                    sub.env = env;
                    sub.mock_tools = mocks;
                    sub.cost_budget = budget;
                    sub.irreversible_crossed = Some(arm_crossed);
                    sub.parallel_cancel = Some(arm_cancel);
                    sub.dispatch_count = Some(arm_count);
                    sub.runtime.emit_host_event(PARALLEL_BRANCH_STARTED, serde_json::json!({ "index": i, "name": name }));
                    let outcome = sub.eval_expr(expr).await;
                    sub.record_branch_finished(i, name, &outcome);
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
            let mut settled: Vec<Option<(Result<ExprFlow, InterpError>, f64)>> = (0..arms.len()).map(|_| None).collect();
            {
                use futures::stream::StreamExt;
                while let Some((i, outcome, cost)) = tasks.next().await {
                    let real_error = matches!(
                        &outcome,
                        Err(e) if !matches!(e.kind, InterpErrorKind::ParallelArmCancelled)
                    );
                    settled[i] = Some((outcome, cost));
                    if real_error {
                        cancel.store(true, std::sync::atomic::Ordering::SeqCst);
                    }
                    if !cancel.load(std::sync::atomic::Ordering::SeqCst) {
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
                .map(|s| s.unwrap_or_else(|| (Err(InterpError::new(InterpErrorKind::ParallelArmCancelled, span)), 0.0)))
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
        self.runtime.emit_host_event(
            PARALLEL_OUTCOMES,
            serde_json::json!({
                "guarantee": crate::parallel_profile::GUARANTEE_ID_PARALLEL_CANCELLATION_REVERSIBILITY,
                "arms": arms
                    .iter()
                    .zip(results.iter())
                    .zip(crossed_flags.iter().zip(count_flags.iter()))
                    .map(|((arm, (outcome, cost)), (crossed, count))| {
                        serde_json::json!({
                            "name": arm.name,
                            "outcome": outcome_tag(outcome),
                            // What the arm actually spent, charged above.
                            "cost": cost,
                            "crossed_irreversible": crossed.load(std::sync::atomic::Ordering::SeqCst),
                            // The tool-dispatch count at which this
                            // arm terminated — the boundary replay
                            // reproduces a cancellation at (52d-3).
                            "dispatch_count": count.load(std::sync::atomic::Ordering::SeqCst),
                        })
                    })
                    .collect::<Vec<_>>(),
            }),
        );
        Ok(results.into_iter().map(|(outcome, _)| outcome).collect())
    }
}
