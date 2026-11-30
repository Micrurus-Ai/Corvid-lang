//! `parallel:` block tests (slice 46e).
//!
//! The load-bearing proof: a concurrent run records an ARM-ORDERED
//! trace (buffers flush at the join in arm order, so the trace is
//! indistinguishable from sequential arm-order execution), and a
//! Substitute-mode replay of that trace reproduces the identical
//! result while consuming events with the ordinary sequential
//! cursor — zero schema changes, zero new matching rules.

use super::*;
use corvid_runtime::tracing::Tracer;
use corvid_runtime::{MockAdapter, RuntimeError};
use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering};

fn tool_boom(msg: &str) -> RuntimeError {
    RuntimeError::ToolFailed {
        tool: "boom".into(),
        message: msg.into(),
    }
}

/// Read the per-arm outcome tags recorded by the `parallel.outcomes`
/// host event (slice 52d-2) from a trace file: `(arm_name, outcome,
/// crossed_irreversible)` in arm order. With nested groups this is the
/// outermost group's, whose record closes last.
fn parallel_outcomes(trace_path: &std::path::Path) -> Vec<(String, String, bool)> {
    let text = std::fs::read_to_string(trace_path).expect("trace readable");
    for line in text.lines().rev() {
        let v: serde_json::Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(_) => continue,
        };
        if v.get("name").and_then(|n| n.as_str()) != Some("parallel.outcomes") {
            continue;
        }
        let arms = v["payload"]["arms"].as_array().expect("arms array");
        return arms
            .iter()
            .map(|a| {
                (
                    a["name"].as_str().unwrap_or("").to_string(),
                    a["outcome"].as_str().unwrap_or("").to_string(),
                    a["crossed_irreversible"].as_bool().unwrap_or(false),
                )
            })
            .collect();
    }
    panic!("no parallel.outcomes event in trace");
}

const PARALLEL_SRC: &str = "\
public effect llm_call:
    cost: $0.01
    reversible: true

prompt ask_weather(city: String) -> String uses llm_call:
    \"Weather in {city}?\"

prompt ask_news(city: String) -> String uses llm_call:
    \"News in {city}?\"

agent main(city: String) -> String:
    parallel:
        weather = ask_weather(city)
        news = ask_news(city)
    return weather + \"|\" + news
";

fn mock() -> MockAdapter {
    MockAdapter::new("mock-1")
        .reply("ask_weather", serde_json::json!("sunny"))
        .reply("ask_news", serde_json::json!("quiet"))
}

#[tokio::test]
async fn parallel_arms_join_and_bind() {
    let ir = ir_of(PARALLEL_SRC);
    let rt = Runtime::builder()
        .llm(Arc::new(mock()))
        .default_model("mock-1")
        .build();
    let out = run_agent(&ir, "main", vec![Value::String(Arc::from("Nairobi"))], &rt)
        .await
        .expect("parallel run");
    let Value::String(s) = out else {
        panic!("expected String, got {out:?}");
    };
    assert_eq!(&*s, "sunny|quiet");
}

#[tokio::test]
async fn parallel_trace_is_arm_ordered_and_replays_identically() {
    let dir = tempfile::tempdir().expect("tempdir");
    let trace_path = dir.path().join("parallel.jsonl");

    // 1. RECORD: concurrent arms, arm-ordered flush.
    let ir = ir_of(PARALLEL_SRC);
    {
        let tracer = Tracer::open_path(&trace_path, "r-parallel");
        let rt = Runtime::builder()
            .llm(Arc::new(mock()))
            .default_model("mock-1")
            .tracer(tracer)
            .build();
        let out = run_agent(&ir, "main", vec![Value::String(Arc::from("Nairobi"))], &rt)
            .await
            .expect("recorded run");
        let Value::String(s) = out else {
            panic!("expected String");
        };
        assert_eq!(&*s, "sunny|quiet");
    }

    // 2. The trace's llm events appear IN ARM ORDER regardless of
    //    completion order: ask_weather strictly before ask_news.
    let text = std::fs::read_to_string(&trace_path).expect("trace readable");
    let weather_pos = text.find("ask_weather").expect("weather event recorded");
    let news_pos = text.find("ask_news").expect("news event recorded");
    assert!(
        weather_pos < news_pos,
        "arm buffers must flush in arm order"
    );

    // 3. REPLAY: Substitute mode reproduces the identical result
    //    through the ordinary sequential cursor.
    let replay_rt = Runtime::builder()
        .llm(Arc::new(mock()))
        .default_model("mock-1")
        .replay_from(&trace_path)
        .build();
    let out = run_agent(
        &ir,
        "main",
        vec![Value::String(Arc::from("Nairobi"))],
        &replay_rt,
    )
    .await
    .expect("replayed run");
    let Value::String(s) = out else {
        panic!("expected String");
    };
    assert_eq!(&*s, "sunny|quiet", "replay must reproduce the join");
}

// ---- Reversibility-guarded cancellation (slice 52d-2) ----------------

const CANCEL_SRC: &str = "\
effect risky:
    cost: $0.0
    trust: autonomous
    reversible: false

effect safe:
    cost: $0.0
    trust: autonomous

tool commit_write() -> Bool uses risky
tool boom() -> Bool uses safe
tool after_commit() -> Bool uses safe
tool tick() -> Bool uses safe

agent arm_committed() -> Bool:
    x = commit_write()
    y = after_commit()
    return y

agent arm_loop() -> Bool:
    result = true
    for i in range(0, 2000):
        result = tick()
    return result

agent worker_rule() -> Bool:
    parallel:
        a = boom_wait()
        b = arm_committed()
    return b

agent worker_cancel() -> Bool:
    parallel:
        a = boom()
        b = arm_loop()
    return b

tool boom_wait() -> Bool uses safe

agent worker_multi() -> Bool:
    parallel:
        a = boom()
        b = arm_loop()
        c = arm_loop()
    return a

agent inner_par() -> Bool:
    parallel:
        p = tick()
        q = tick()
    return p

agent arm_outer_b() -> Bool:
    x = inner_par()
    return x

agent worker_nested() -> Bool:
    parallel:
        a = arm_outer_b()
        b = arm_outer_b()
    return a
";

/// Record a run, drop the `parallel.outcomes` line, return the corrupt
/// trace path.
fn corrupt_trace_drop_outcomes(src: &std::path::Path, dst: &std::path::Path) {
    let text = std::fs::read_to_string(src).unwrap();
    let kept: String = text
        .lines()
        .filter(|l| !l.contains("\"parallel.outcomes\""))
        .map(|l| format!("{l}\n"))
        .collect();
    std::fs::write(dst, kept).unwrap();
}

/// THE RULE (deterministic): an arm that has crossed a non-reversible
/// effect boundary runs to completion even when a sibling fails fast.
/// `boom_wait` (arm `a`) blocks until arm `b` has dispatched its
/// irreversible `commit_write`, then fails — so `b` is provably past
/// the boundary when the failure fires. `b` must still complete.
#[tokio::test]
async fn arm_past_irreversible_boundary_is_not_cancelled() {
    let ir = ir_of(CANCEL_SRC);
    let dir = tempfile::tempdir().unwrap();
    let trace_path = dir.path().join("rule.jsonl");

    let committed = Arc::new(tokio::sync::Notify::new());
    let committed_signal = committed.clone();
    let committed_wait = committed.clone();
    let after_ran = Arc::new(AtomicBool::new(false));
    let after_ran_h = after_ran.clone();

    let rt = Runtime::builder()
        .tracer(Tracer::open_path(&trace_path, "r-rule"))
        // Arm b: commit_write crosses the irreversible boundary, then
        // signals arm a that it may fail.
        .tool("commit_write", move |_| {
            let signal = committed_signal.clone();
            async move {
                signal.notify_one();
                Ok(json!(true))
            }
        })
        // Arm b's second call — proves b kept running past the boundary.
        .tool("after_commit", move |_| {
            let after = after_ran_h.clone();
            async move {
                after.store(true, Ordering::SeqCst);
                Ok(json!(true))
            }
        })
        // Arm a: wait until b has committed, THEN fail.
        .tool("boom_wait", move |_| {
            let wait = committed_wait.clone();
            async move {
                wait.notified().await;
                Err(tool_boom("boom after b committed"))
            }
        })
        .build();

    // The block errors (arm a failed), but arm b must have completed.
    let out = run_agent(&ir, "worker_rule", vec![], &rt).await;
    assert!(out.is_err(), "block errors because arm a failed: {out:?}");
    assert!(
        after_ran.load(Ordering::SeqCst),
        "arm b must run PAST its irreversible boundary to completion"
    );

    let outcomes = parallel_outcomes(&trace_path);
    let b = outcomes
        .iter()
        .find(|(name, ..)| name == "b")
        .expect("arm b recorded");
    assert_eq!(b.1, "completed", "the crossed arm must complete: {outcomes:?}");
    assert!(b.2, "arm b must be marked as having crossed the boundary");
    let a = outcomes.iter().find(|(name, ..)| name == "a").unwrap();
    assert_eq!(a.1, "errored", "arm a is the failing arm: {outcomes:?}");
}

/// A REVERSIBLE in-flight arm IS cancelled when a sibling fails fast.
/// Arm `a` fails immediately; arm `b` loops calling a reversible tool
/// that yields each iteration, so the scheduler sets the cancel flag
/// and `b` stops cooperatively at its next tool dispatch — long before
/// its 2000 iterations finish.
#[tokio::test]
async fn reversible_arm_is_cancelled_after_a_sibling_fails() {
    let ir = ir_of(CANCEL_SRC);
    let dir = tempfile::tempdir().unwrap();
    let trace_path = dir.path().join("cancel.jsonl");

    let rt = Runtime::builder()
        .tracer(Tracer::open_path(&trace_path, "r-cancel"))
        .tool("boom", |_| async move {
            Err(tool_boom("boom immediately"))
        })
        .tool("tick", |_| async move {
            tokio::task::yield_now().await;
            Ok(json!(true))
        })
        .build();

    let out = run_agent(&ir, "worker_cancel", vec![], &rt).await;
    assert!(out.is_err(), "block errors because arm a failed");

    let outcomes = parallel_outcomes(&trace_path);
    let b = outcomes.iter().find(|(name, ..)| name == "b").unwrap();
    assert_eq!(
        b.1, "cancelled",
        "the reversible looping arm must be cancelled, not run to completion: {outcomes:?}"
    );
    assert!(!b.2, "a cancelled reversible arm never crossed the boundary");
}

/// 52d-3: replaying a recorded cancelling run REPRODUCES the recorded
/// cancellation deterministically instead of diverging. Before 52d-3,
/// re-running the timing-dependent cancelling block concurrently under
/// Substitute mode diverged (`ReplayDivergence step 0`). Now the
/// `parallel` block, on replay, reads the recorded per-arm outcomes and
/// runs arms sequentially with each cancelled arm capped at its recorded
/// dispatch count — so `boom` (arm a) errors as recorded and the
/// reversible looping arm b stops at its recorded boundary.
#[tokio::test]
async fn replay_reproduces_a_recorded_cancellation() {
    let ir = ir_of(CANCEL_SRC);
    let dir = tempfile::tempdir().unwrap();
    let trace_path = dir.path().join("cancel_replay.jsonl");

    // RECORD a cancelling run.
    {
        let rt = Runtime::builder()
            .tracer(Tracer::open_path(&trace_path, "r-cancel-replay"))
            .tool("boom", |_| async move { Err(tool_boom("boom")) })
            .tool("tick", |_| async move {
                tokio::task::yield_now().await;
                Ok(json!(true))
            })
            .build();
        let out = run_agent(&ir, "worker_cancel", vec![], &rt).await;
        assert!(out.is_err(), "recorded run errors (arm a failed)");
    }

    // REPLAY must reproduce the RECORDED error (boom), never a
    // ReplayDivergence.
    let replay_rt = Runtime::builder().replay_from(&trace_path).build();
    let out = run_agent(&ir, "worker_cancel", vec![], &replay_rt).await;
    let err = out.expect_err("replay must reproduce the recorded error");
    let msg = format!("{:?}", err.kind);
    assert!(
        msg.contains("boom"),
        "replay must reproduce the recorded `boom` error: {msg}"
    );
    assert!(
        !msg.contains("Divergence"),
        "replay must NOT diverge — it must reproduce the recorded cancellation: {msg}"
    );
}

/// Adversarial: MULTIPLE reversible arms cancelled in one block. Arm a
/// fails; arms b and c both loop reversibly and are both cancelled.
/// Replay must reproduce all three outcomes without diverging.
#[tokio::test]
async fn replay_reproduces_multiple_cancellations() {
    let ir = ir_of(CANCEL_SRC);
    let dir = tempfile::tempdir().unwrap();
    let trace_path = dir.path().join("multi.jsonl");
    {
        let rt = Runtime::builder()
            .tracer(Tracer::open_path(&trace_path, "r-multi"))
            .tool("boom", |_| async move { Err(tool_boom("boom")) })
            .tool("tick", |_| async move {
                tokio::task::yield_now().await;
                Ok(json!(true))
            })
            .build();
        let out = run_agent(&ir, "worker_multi", vec![], &rt).await;
        assert!(out.is_err());
        let outcomes = parallel_outcomes(&trace_path);
        assert_eq!(outcomes[0].1, "errored");
        assert_eq!(outcomes[1].1, "cancelled");
        assert_eq!(outcomes[2].1, "cancelled");
    }
    let replay_rt = Runtime::builder().replay_from(&trace_path).build();
    let err = run_agent(&ir, "worker_multi", vec![], &replay_rt)
        .await
        .expect_err("replay reproduces the block error");
    let msg = format!("{:?}", err.kind);
    assert!(msg.contains("boom") && !msg.contains("Divergence"), "{msg}");
}

/// Adversarial: a SHIELDED (irreversible) arm reaches its recorded
/// TERMINAL state on replay — it is never capped/cancelled. Records the
/// rule scenario (arm b commits an irreversible write and completes),
/// then replays and asserts the run reproduces without diverging.
#[tokio::test]
async fn replay_reproduces_a_shielded_arm_reaching_its_terminal() {
    let ir = ir_of(CANCEL_SRC);
    let dir = tempfile::tempdir().unwrap();
    let trace_path = dir.path().join("shield.jsonl");
    {
        let committed = Arc::new(tokio::sync::Notify::new());
        let sig = committed.clone();
        let wait = committed.clone();
        let rt = Runtime::builder()
            .tracer(Tracer::open_path(&trace_path, "r-shield"))
            .tool("commit_write", move |_| {
                let s = sig.clone();
                async move {
                    s.notify_one();
                    Ok(json!(true))
                }
            })
            .tool("after_commit", |_| async move { Ok(json!(true)) })
            .tool("boom_wait", move |_| {
                let w = wait.clone();
                async move {
                    w.notified().await;
                    Err(tool_boom("boom after commit"))
                }
            })
            .build();
        let out = run_agent(&ir, "worker_rule", vec![], &rt).await;
        assert!(out.is_err(), "block errors (arm a failed)");
        let outcomes = parallel_outcomes(&trace_path);
        let b = outcomes.iter().find(|(n, ..)| n == "b").unwrap();
        assert_eq!(b.1, "completed", "recorded: crossed arm completed");
        assert!(b.2, "recorded: arm b crossed the boundary");
    }
    // REPLAY: the shielded arm reaches its recorded terminal (completed);
    // the block reproduces the recorded error without diverging.
    let replay_rt = Runtime::builder().replay_from(&trace_path).build();
    let err = run_agent(&ir, "worker_rule", vec![], &replay_rt)
        .await
        .expect_err("replay reproduces the block error");
    let msg = format!("{:?}", err.kind);
    assert!(msg.contains("boom") && !msg.contains("Divergence"), "{msg}");
}

/// Adversarial: NESTED `parallel` blocks. An outer block's arms each run
/// an inner `parallel` block. Replay must pair each block's recorded
/// outcomes with the right block (bracket-matched, entry order) and
/// reproduce the (non-cancelling) run identically.
#[tokio::test]
async fn replay_reproduces_nested_parallel_blocks() {
    let ir = ir_of(CANCEL_SRC);
    let dir = tempfile::tempdir().unwrap();
    let trace_path = dir.path().join("nested.jsonl");
    {
        let rt = Runtime::builder()
            .tracer(Tracer::open_path(&trace_path, "r-nested"))
            .tool("tick", |_| async move { Ok(json!(true)) })
            .build();
        let out = run_agent(&ir, "worker_nested", vec![], &rt).await;
        assert!(out.is_ok(), "nested run completes: {out:?}");
    }
    let replay_rt = Runtime::builder().replay_from(&trace_path).build();
    let out = run_agent(&ir, "worker_nested", vec![], &replay_rt).await;
    assert!(
        out.is_ok(),
        "nested parallel replay must reproduce, not diverge: {out:?}"
    );
}

/// Adversarial: a MISSING/corrupt cancellation record. With the
/// `parallel.outcomes` line dropped from the trace, replay has no
/// per-arm outcomes to cap with, so a reversible arm runs unbounded and
/// diverges HONESTLY — it must never silently produce a wrong result or
/// panic.
#[tokio::test]
async fn replay_with_missing_outcomes_record_diverges_honestly() {
    let ir = ir_of(CANCEL_SRC);
    let dir = tempfile::tempdir().unwrap();
    let good = dir.path().join("good.jsonl");
    let corrupt = dir.path().join("corrupt.jsonl");
    {
        let rt = Runtime::builder()
            .tracer(Tracer::open_path(&good, "r-corrupt"))
            .tool("boom", |_| async move { Err(tool_boom("boom")) })
            .tool("tick", |_| async move {
                tokio::task::yield_now().await;
                Ok(json!(true))
            })
            .build();
        let _ = run_agent(&ir, "worker_cancel", vec![], &rt).await;
    }
    corrupt_trace_drop_outcomes(&good, &corrupt);

    let replay_rt = Runtime::builder().replay_from(&corrupt).build();
    let out = run_agent(&ir, "worker_cancel", vec![], &replay_rt).await;
    // It must be an error (honest), not a silent success. A panic would
    // fail the test outright.
    assert!(
        out.is_err(),
        "a corrupt trace missing the outcomes record must diverge honestly, not succeed: {out:?}"
    );
}

// ---- Nested groups: cancellation reaches down, crossing reaches up ----

const NESTED_SRC: &str = "\
effect risky:
    cost: $0.0
    trust: autonomous
    reversible: false

effect safe:
    cost: $0.0
    trust: autonomous

tool boom() -> Bool uses safe
tool boom_wait() -> Bool uses safe
tool tick() -> Bool uses safe
tool commit_write() -> Bool uses risky
tool wait_for_boom() -> Bool uses safe
tool after_inner() -> Bool uses safe

agent ticks() -> Bool:
    result = true
    for i in range(0, 2000):
        result = tick()
    return result

agent inner_ticks() -> Bool:
    parallel:
        p = ticks()
        q = ticks()
    return p

agent outer_cancel() -> Bool:
    parallel:
        a = boom()
        b = inner_ticks()
    return b

agent inner_commit() -> Bool:
    parallel:
        p = commit_write()
        q = wait_for_boom()
    return p

agent arm_commits_inside() -> Bool:
    x = inner_commit()
    y = after_inner()
    return y

agent outer_shield() -> Bool:
    parallel:
        a = boom_wait()
        b = arm_commits_inside()
    return b
";

/// When an arm's group is cancelled, the arms of a group nested inside it
/// stop at their next tool call too. Arm `a` fails at once; arm `b` runs a
/// `parallel:` block of two arms that would call `tick` 4000 times between
/// them. They stop long before, and `b` is cancelled, with no partial
/// result, and the run fails with `a`'s error.
#[tokio::test]
async fn cancelling_an_arm_stops_the_group_nested_inside_it() {
    let ir = ir_of(NESTED_SRC);
    let dir = tempfile::tempdir().unwrap();
    let trace_path = dir.path().join("nested_cancel.jsonl");
    let ticks = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    {
        let counted = ticks.clone();
        let rt = Runtime::builder()
            .tracer(Tracer::open_path(&trace_path, "r-nested-cancel"))
            .tool("boom", |_| async move { Err(tool_boom("boom immediately")) })
            .tool("tick", move |_| {
                let counted = counted.clone();
                async move {
                    counted.fetch_add(1, Ordering::SeqCst);
                    tokio::task::yield_now().await;
                    Ok(json!(true))
                }
            })
            .build();
        let err = run_agent(&ir, "outer_cancel", vec![], &rt).await.expect_err("arm a fails");
        assert!(format!("{:?}", err.kind).contains("boom immediately"), "the failure is a's: {err:?}");
    }
    assert!(ticks.load(Ordering::SeqCst) < 4000, "the nested arms ran to the end: {} ticks", ticks.load(Ordering::SeqCst));
    let outer = parallel_outcomes(&trace_path);
    let b = outer.iter().find(|(name, ..)| name == "b").expect("arm b recorded");
    assert_eq!(b.1, "cancelled", "{outer:?}");

    // The recording replays to the same failure without diverging.
    let replay_rt = Runtime::builder().replay_from(&trace_path).build();
    let err = run_agent(&ir, "outer_cancel", vec![], &replay_rt).await.expect_err("replay reproduces the failure");
    let msg = format!("{:?}", err.kind);
    assert!(msg.contains("boom immediately") && !msg.contains("Divergence"), "{msg}");
}

/// A nested arm that dispatches a non-reversible tool shields the arm it
/// runs inside: arm `b`'s nested block commits a write, its sibling `a`
/// then fails, and `b` still runs `after_inner` to completion.
#[tokio::test]
async fn a_non_reversible_step_in_a_nested_group_shields_the_enclosing_arm() {
    let ir = ir_of(NESTED_SRC);
    let dir = tempfile::tempdir().unwrap();
    let trace_path = dir.path().join("nested_shield.jsonl");
    let committed = Arc::new(tokio::sync::Notify::new());
    let failed = Arc::new(tokio::sync::Notify::new());
    let after_ran = Arc::new(AtomicBool::new(false));
    let rt = Runtime::builder()
        .tracer(Tracer::open_path(&trace_path, "r-nested-shield"))
        .tool("commit_write", {
            let committed = committed.clone();
            move |_| {
                let committed = committed.clone();
                async move {
                    committed.notify_one();
                    Ok(json!(true))
                }
            }
        })
        .tool("boom_wait", {
            let committed = committed.clone();
            let failed = failed.clone();
            move |_| {
                let committed = committed.clone();
                let failed = failed.clone();
                async move {
                    committed.notified().await;
                    failed.notify_one();
                    Err(tool_boom("boom after the nested commit"))
                }
            }
        })
        // Holds the nested block open until `a` has failed, and long enough
        // for the outer group to see it, so `b` reaches `after_inner` with
        // its group already cancelled.
        .tool("wait_for_boom", {
            let failed = failed.clone();
            move |_| {
                let failed = failed.clone();
                async move {
                    failed.notified().await;
                    for _ in 0..50 {
                        tokio::task::yield_now().await;
                    }
                    Ok(json!(true))
                }
            }
        })
        .tool("after_inner", {
            let after_ran = after_ran.clone();
            move |_| {
                let after_ran = after_ran.clone();
                async move {
                    after_ran.store(true, Ordering::SeqCst);
                    Ok(json!(true))
                }
            }
        })
        .build();
    let out = run_agent(&ir, "outer_shield", vec![], &rt).await;
    assert!(out.is_err(), "the block fails with a's error: {out:?}");
    assert!(after_ran.load(Ordering::SeqCst), "arm b was cancelled though its nested arm had committed a write");
    let outer = parallel_outcomes(&trace_path);
    let b = outer.iter().find(|(name, ..)| name == "b").expect("arm b recorded");
    assert_eq!((b.1.as_str(), b.2), ("completed", true), "b completes, marked past a non-reversible step: {outer:?}");
}
