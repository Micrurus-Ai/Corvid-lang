use super::*;

#[test]
fn durable_queue_enforces_loop_budget_limits_with_audit() {
    let queue = DurableQueueRuntime::open_in_memory().unwrap();
    let job = queue
        .enqueue(
            "daily_brief_agent",
            serde_json::json!({"user": "u1"}),
            1,
            0.20,
            Some("llm+tools".to_string()),
            Some("replay:brief:u1".to_string()),
        )
        .unwrap();
    queue
        .set_loop_limits(&job.id, Some(3), Some(1_000), Some(0.20), Some(2))
        .unwrap();

    let first = queue
        .record_loop_usage_at(&job.id, 1, 250, 0.05, 1, "worker-a", 10_000)
        .unwrap();
    assert!(first.violated_bounds.is_empty());
    assert_eq!(first.usage.steps, 1);
    assert_eq!(
        queue.get(&job.id).unwrap().unwrap().status,
        QueueJobStatus::Pending
    );

    let exceeded = queue
        .record_loop_usage_at(&job.id, 3, 900, 0.16, 2, "worker-a", 10_100)
        .unwrap();
    assert_eq!(exceeded.usage.steps, 4);
    assert_eq!(exceeded.usage.wall_ms, 1_150);
    assert_eq!(exceeded.usage.tool_calls, 3);
    assert!(exceeded
        .violated_bounds
        .iter()
        .any(|bound| bound.starts_with("max_steps:4>3")));
    assert!(exceeded
        .violated_bounds
        .iter()
        .any(|bound| bound.starts_with("max_wall_ms:1150>1000")));
    assert!(exceeded
        .violated_bounds
        .iter()
        .any(|bound| bound.starts_with("max_spend_usd:0.210000>0.200000")));
    assert!(exceeded
        .violated_bounds
        .iter()
        .any(|bound| bound.starts_with("max_tool_calls:3>2")));

    let stopped = queue.get(&job.id).unwrap().unwrap();
    assert_eq!(stopped.status, QueueJobStatus::LoopBudgetExceeded);
    assert_eq!(stopped.failure_kind.as_deref(), Some("loop_bound_exceeded"));
    assert!(stopped
        .failure_fingerprint
        .as_deref()
        .unwrap_or_default()
        .contains("max_steps:4>3"));
    let audit = queue.job_audit_events(&job.id).unwrap();
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0].event_kind, "loop_bound_exceeded");
    assert_eq!(audit[0].actor, "worker-a");
    assert_eq!(audit[0].status_after, "loop_budget_exceeded");
    assert!(queue
        .record_loop_usage_at(&job.id, 1, 1, 0.01, 0, "worker-a", 10_200)
        .is_err());
}

/// Slice 35V2-P38-D-LR (adversarial): after the runner has
/// forcibly terminated a job for blowing its loop budget, any
/// later `record_loop_usage` call from the same (or another)
/// worker must be refused. Without this, a stale worker that
/// kept running after the termination could keep charging
/// spend / steps / tool calls against a job that is supposed to
/// be terminal — silently defeating the budget enforcement.
#[test]
fn durable_queue_refuses_loop_usage_after_budget_exceeded_termination() {
    let queue = DurableQueueRuntime::open_in_memory().unwrap();
    let job = queue
        .enqueue(
            "agent_loop",
            serde_json::json!({"n": 1}),
            1,
            0.10,
            None,
            None,
        )
        .unwrap();
    queue
        .set_loop_limits(&job.id, Some(2), None, None, None)
        .unwrap();
    // Push past max_steps in one update → job enters
    // LoopBudgetExceeded with the loop_bound_exceeded audit row.
    let exceeded = queue
        .record_loop_usage_at(&job.id, 3, 0, 0.0, 0, "worker-a", 10_000)
        .unwrap();
    assert!(!exceeded.violated_bounds.is_empty());
    let terminal = queue.get(&job.id).unwrap().unwrap();
    assert_eq!(terminal.status, QueueJobStatus::LoopBudgetExceeded);

    // A second worker, ignorant of the termination, tries to
    // charge another step. The runtime must refuse.
    let err = queue
        .record_loop_usage_at(&job.id, 1, 0, 0.0, 0, "worker-b", 10_500)
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("terminal") || err.contains("cannot record"),
        "expected terminal-state rejection, got: {err}"
    );

    // The terminal state must be unchanged — no stealthy
    // increment leaked through.
    let still_terminal = queue.get(&job.id).unwrap().unwrap();
    assert_eq!(still_terminal.status, QueueJobStatus::LoopBudgetExceeded);
}

#[test]
fn durable_queue_escalates_or_terminates_stalled_loops_with_audit() {
    let queue = DurableQueueRuntime::open_in_memory().unwrap();
    let escalated = queue
        .enqueue(
            "agent_loop",
            serde_json::json!({"n": 1}),
            1,
            0.1,
            None,
            None,
        )
        .unwrap();
    let terminated = queue
        .enqueue(
            "agent_loop",
            serde_json::json!({"n": 2}),
            1,
            0.1,
            None,
            None,
        )
        .unwrap();

    queue
        .set_stall_policy(&escalated.id, 1_000, JobStallAction::Escalate)
        .unwrap();
    queue
        .set_stall_policy(&terminated.id, 1_000, JobStallAction::Terminate)
        .unwrap();
    queue
        .record_loop_heartbeat_at(
            &escalated.id,
            "worker-a",
            Some("step 1".to_string()),
            10_000,
        )
        .unwrap();
    queue
        .record_loop_heartbeat_at(
            &terminated.id,
            "worker-b",
            Some("step 1".to_string()),
            20_000,
        )
        .unwrap();

    let healthy = queue
        .check_stall_at(&escalated.id, "watchdog", 10_500)
        .unwrap();
    assert!(!healthy.stalled);
    assert_eq!(healthy.elapsed_ms, 500);

    let stalled = queue
        .check_stall_at(&escalated.id, "watchdog", 11_001)
        .unwrap();
    assert!(stalled.stalled);
    assert_eq!(stalled.action_taken.as_deref(), Some("escalate"));
    let job = queue.get(&escalated.id).unwrap().unwrap();
    assert_eq!(job.status, QueueJobStatus::LoopStallEscalated);
    assert_eq!(job.failure_kind.as_deref(), Some("loop_stalled"));
    let audit = queue.job_audit_events(&escalated.id).unwrap();
    assert_eq!(audit[0].event_kind, "loop_stalled_escalate");
    assert_eq!(audit[0].status_after, "loop_stall_escalated");
    assert!(audit[0]
        .reason
        .as_deref()
        .unwrap_or_default()
        .contains("elapsed_ms=1001"));

    let terminated_check = queue
        .check_stall_at(&terminated.id, "watchdog", 21_001)
        .unwrap();
    assert!(terminated_check.stalled);
    assert_eq!(terminated_check.action_taken.as_deref(), Some("terminate"));
    let job = queue.get(&terminated.id).unwrap().unwrap();
    assert_eq!(job.status, QueueJobStatus::LoopStallTerminated);
    let audit = queue.job_audit_events(&terminated.id).unwrap();
    assert_eq!(audit[0].event_kind, "loop_stalled_terminate");
    assert_eq!(audit[0].status_after, "loop_stall_terminated");
}

/// A spend limit that is not a number of dollars, zero or more, used to be
/// dropped, so the loop ran with no spend limit at all. It is refused by
/// name, and nothing is stored.
#[test]
fn a_loop_spend_limit_that_is_not_a_dollar_amount_is_refused() {
    let queue = DurableQueueRuntime::open_in_memory().unwrap();
    let job = queue
        .enqueue("brief", serde_json::json!({}), 0, 0.0, None, None)
        .unwrap();
    for bad in [-0.5, f64::NAN, f64::INFINITY] {
        let err = queue
            .set_loop_limits(&job.id, Some(3), None, Some(bad), None)
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("std.queue loop limit max_spend_usd must be a number of dollars, zero or more"),
            "{err}"
        );
    }
    assert!(queue.loop_limits(&job.id).unwrap().is_none());

    // Zero is a limit of no spend at all: the first cent stops the loop.
    queue
        .set_loop_limits(&job.id, None, None, Some(0.0), None)
        .unwrap();
    let report = queue
        .record_loop_usage_at(&job.id, 1, 0, 0.01, 0, "worker-a", 10_000)
        .unwrap();
    assert!(report
        .violated_bounds
        .iter()
        .any(|bound| bound.starts_with("max_spend_usd:0.010000>0.000000")));
}

/// A step's spend that is negative or not a number used to be recorded as
/// nothing, hiding what the step spent. It is refused by name.
#[test]
fn a_loop_step_spend_that_is_not_a_dollar_amount_is_refused() {
    let queue = DurableQueueRuntime::open_in_memory().unwrap();
    let job = queue
        .enqueue("brief", serde_json::json!({}), 0, 0.0, None, None)
        .unwrap();
    for bad in [-0.01, f64::NAN, f64::NEG_INFINITY] {
        let err = queue
            .record_loop_usage_at(&job.id, 1, 0, bad, 0, "worker-a", 10_000)
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("std.queue loop usage spend_usd must be a number of dollars, zero or more"),
            "{err}"
        );
    }
    assert!(queue.loop_usage(&job.id).unwrap().is_none());
}
