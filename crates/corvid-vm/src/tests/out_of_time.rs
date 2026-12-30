//! A run past its request's time limit stops between two steps, whichever
//! way it is going on (`interp/out_of_time.rs`): repeating a lambda, in the
//! arms of a fan-out, inside agents it calls, or waiting for a tool.

use super::*;
use corvid_runtime::request_limit::RequestLimit;
use corvid_runtime::request_stop::RequestStop;
use std::time::{Duration, Instant};

const BUSY: &str = "\
tool wait_for_ever() -> Int

agent turn(from: Int) -> Int:
    turns = from
    while turns >= 0:
        turns = turns + 1
    return turns

agent calls_down(depth: Int) -> Int:
    if depth == 0:
        return turn(0)
    return calls_down(depth - 1)

agent fans_out() -> Int:
    all = parallel for n in range(0, 6), at most 2:
        turn(n)
    return all.length()

agent maps() -> Int:
    total = 0
    while true:
        total = range(0, 1000).map(n -> n + 1).length()
    return total

agent waits() -> Int:
    return try wait_for_ever() on error retry 5 times backoff linear 0 else 7
";

#[tokio::test]
async fn every_way_of_going_on_is_stopped_at_the_limit() {
    let ir = ir_of(BUSY);
    let base = Runtime::builder().tool("wait_for_ever", |_| std::future::pending()).build();
    for (agent, args) in [("turn", vec![Value::Int(0)]), ("calls_down", vec![Value::Int(20)]), ("fans_out", vec![]), ("maps", vec![]), ("waits", vec![])] {
        let runtime = base.with_request_stop(RequestStop::started(RequestLimit::Seconds(1)).unwrap());
        let started = Instant::now();
        let stopped = run_agent(&ir, agent, args, &runtime).await.unwrap_err();
        assert!(matches!(stopped.kind, InterpErrorKind::RequestTimeLimit { seconds: 1 }), "{agent}: {stopped}");
        assert!(!stopped.is_outage(), "no `try` takes it");
        assert_eq!(stopped.as_recorded(), "this request did not finish within its 1-second limit");
        let took = started.elapsed();
        assert!(took >= Duration::from_millis(990) && took < Duration::from_millis(1_800), "{agent} ran for {took:?}");
    }
}

/// A busy run gives way: on one thread, other work goes on beside it.
#[tokio::test]
async fn a_busy_run_leaves_its_thread_to_others_now_and_then() {
    let ir = ir_of(BUSY);
    let runtime = Runtime::builder().build().with_request_stop(RequestStop::started(RequestLimit::Seconds(1)).unwrap());
    let beside = async {
        let started = Instant::now();
        for _ in 0..5 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        started.elapsed()
    };
    let (stopped, beside) = tokio::join!(run_agent(&ir, "turn", vec![Value::Int(0)], &runtime), beside);
    assert!(stopped.is_err());
    assert!(beside < Duration::from_millis(800), "the other work waited for the run: {beside:?}");
}
