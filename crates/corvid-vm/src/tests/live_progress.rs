//! Live fan-out progress on the interpreter (live fan-out progress FP-1): a
//! watched run's groups report each branch as it starts and ends, not when
//! the trace buffers flush at the join.

use super::*;
use corvid_runtime::run_progress::{GroupProgress, RunProgress};
use corvid_runtime::RuntimeError;
use serde_json::json;
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::sync::Notify;

const STEP_SRC: &str = "\
effect slow_call:
    cost: $0.01

tool step(n: Int) -> Int uses slow_call

agent main(items: List<Int>, limit: Int) -> List<Int>:
    return parallel for n in items, at most limit:
        step(n)
";

/// A runtime whose `step` holds item `held` until `release` is notified,
/// fails for `fail_on`, and counts its calls.
fn runtime(held: Option<i64>, release: Arc<Notify>, fail_on: Option<i64>, calls: Arc<AtomicUsize>) -> Runtime {
    Runtime::builder()
        .approver(Arc::new(ProgrammaticApprover::always_yes()))
        .tool("step", move |args| {
            let release = release.clone();
            let calls = calls.clone();
            async move {
                let n = args[0].as_i64().unwrap();
                calls.fetch_add(1, Ordering::SeqCst);
                if Some(n) == held {
                    release.notified().await;
                }
                if Some(n) == fail_on {
                    return Err(RuntimeError::ToolFailed { tool: "step".into(), message: format!("no step for {n}") });
                }
                Ok(json!(n))
            }
        })
        .build()
}

fn ints(values: &[i64]) -> Value {
    Value::List(crate::value::ListValue::new(values.iter().map(|n| Value::Int(*n))))
}

/// The first group's counts once they satisfy `until`, waiting on the run's
/// live snapshots.
async fn wait_for(progress: &RunProgress, until: impl Fn(&GroupProgress) -> bool) -> GroupProgress {
    let mut updates = progress.subscribe();
    loop {
        if let Some(group) = updates.borrow_and_update().groups.first().filter(|group| until(group)) {
            return group.clone();
        }
        tokio::time::timeout(std::time::Duration::from_secs(10), updates.changed())
            .await
            .expect("progress reached the expected counts")
            .expect("the run's progress is still published");
    }
}

/// The decisive case: one branch held open, the other finished. The watcher
/// sees one of two finished before the held branch is released.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_watcher_sees_one_of_two_finished_before_the_held_branch_ends() {
    let ir = Arc::new(ir_of(STEP_SRC));
    let release = Arc::new(Notify::new());
    let calls = Arc::new(AtomicUsize::new(0));
    let progress = RunProgress::new("r1");
    let rt = runtime(Some(1), release.clone(), None, calls.clone()).with_run_progress(progress.clone());
    let run = {
        let ir = ir.clone();
        tokio::spawn(async move { run_agent(&ir, "main", vec![ints(&[1, 2]), Value::Int(2)], &rt).await })
    };

    let midway = wait_for(&progress, |group| group.completed == 1).await;
    assert_eq!((midway.total, midway.running, midway.completed, midway.closed), (2, 1, 1, false));
    assert_eq!(midway.label, "parallel for n");
    assert!(!run.is_finished(), "the held branch keeps the run going");

    release.notify_one();
    run.await.unwrap().expect("the run ends");
    let last = progress.snapshot().groups[0].clone();
    assert_eq!((last.total, last.running, last.completed, last.closed), (2, 0, 2, true));
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

/// A failure cancels the items not yet started; each is counted cancelled
/// exactly once, at the join.
#[tokio::test]
async fn items_cancelled_before_they_start_are_counted_once() {
    let ir = ir_of(STEP_SRC);
    let calls = Arc::new(AtomicUsize::new(0));
    let progress = RunProgress::new("r1");
    let rt = runtime(None, Arc::new(Notify::new()), Some(1), calls.clone()).with_run_progress(progress.clone());
    run_agent(&ir, "main", vec![ints(&[1, 2, 3, 4]), Value::Int(1)], &rt).await.expect_err("the first item fails");
    let group = progress.snapshot().groups[0].clone();
    assert_eq!((group.total, group.errored, group.cancelled, group.completed, group.closed), (4, 1, 3, 0, true));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

/// No items: the group is scheduled and closes at zero.
#[tokio::test]
async fn a_group_with_no_items_closes_at_zero() {
    let ir = ir_of(STEP_SRC);
    let progress = RunProgress::new("r1");
    let rt = runtime(None, Arc::new(Notify::new()), None, Arc::new(AtomicUsize::new(0))).with_run_progress(progress.clone());
    run_agent(&ir, "main", vec![ints(&[]), Value::Int(2)], &rt).await.expect("an empty fan-out");
    let group = progress.snapshot().groups[0].clone();
    assert_eq!((group.total, group.closed), (0, true));
}

/// A run nobody watches reports nothing and runs as before.
#[tokio::test]
async fn an_unwatched_run_is_unchanged() {
    let ir = ir_of(STEP_SRC);
    let rt = runtime(None, Arc::new(Notify::new()), None, Arc::new(AtomicUsize::new(0)));
    assert!(rt.run_progress().is_none());
    run_agent(&ir, "main", vec![ints(&[1, 2]), Value::Int(2)], &rt).await.expect("the run");
}

const ONE_STEP_SRC: &str = "\
effect slow_call:
    cost: $0.01

tool step(n: Int) -> Int uses slow_call

agent once(n: Int) -> Int:
    return step(n)
";

/// What a run's trace says it ended with: the `error` of its
/// `run_completed` event.
fn completed_error(trace_path: &std::path::Path) -> String {
    let text = std::fs::read_to_string(trace_path).expect("the trace is written");
    let ended = text
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .find(|event| event["kind"] == "run_completed")
        .unwrap_or_else(|| panic!("the run's end is recorded:\n{text}"));
    ended["error"].as_str().unwrap_or_default().to_string()
}

/// A run the person who started it cancelled stops with its own kind of
/// stop, in its own words, never as a sibling's failure: the error the
/// program, a test and the run's trace see says the person stopped it.
#[tokio::test]
async fn a_run_its_person_cancelled_says_the_person_stopped_it() {
    let ir = ir_of(ONE_STEP_SRC);
    let dir = tempfile::tempdir().unwrap();
    let trace_path = dir.path().join("stopped.jsonl");
    let calls = Arc::new(AtomicUsize::new(0));
    let counted = calls.clone();
    let progress = RunProgress::new("r1");
    let rt = Runtime::builder()
        .tracer(corvid_runtime::tracing::Tracer::open_path(&trace_path, "r-stopped"))
        .tool("step", move |args| {
            let counted = counted.clone();
            async move {
                counted.fetch_add(1, Ordering::SeqCst);
                Ok(args[0].clone())
            }
        })
        .build()
        .with_run_progress(progress.clone());
    progress.request_cancel();

    let error = run_agent(&ir, "once", vec![Value::Int(1)], &rt).await.expect_err("the run was stopped");
    assert_eq!(calls.load(Ordering::SeqCst), 0, "the stopped call never ran");
    assert_eq!(format!("{:?}", error.kind), "StoppedByPerson", "{error}");
    assert!(!error.is_outage(), "a person's stop is not an outage, so no `try` takes it");
    let said = error.to_string();
    assert!(said.contains(corvid_runtime::activity::PERSON_STOPPED), "{said}");
    assert!(!said.contains("sibling"), "nothing failed: {said}");
    let traced = completed_error(&trace_path);
    assert!(traced.contains(corvid_runtime::activity::PERSON_STOPPED) && !traced.contains("sibling"), "{traced}");
}

/// A fan-out its person cancels while an item is held: the held item
/// finishes, the rest never start, and the run stops as the person's stop.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_fan_out_its_person_cancelled_says_the_person_stopped_it() {
    let ir = Arc::new(ir_of(STEP_SRC));
    let release = Arc::new(Notify::new());
    let calls = Arc::new(AtomicUsize::new(0));
    let progress = RunProgress::new("r1");
    let rt = runtime(Some(1), release.clone(), None, calls.clone()).with_run_progress(progress.clone());
    let run = {
        let ir = ir.clone();
        tokio::spawn(async move { run_agent(&ir, "main", vec![ints(&[1, 2, 3]), Value::Int(1)], &rt).await })
    };
    // The held item is inside its call before the person cancels.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while calls.load(Ordering::SeqCst) == 0 {
        assert!(std::time::Instant::now() < deadline, "the held item never reached its call");
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    progress.request_cancel();
    release.notify_one();

    let error = run.await.unwrap().expect_err("the run was stopped");
    assert_eq!(calls.load(Ordering::SeqCst), 1, "only the held item ran");
    let group = progress.snapshot().groups[0].clone();
    assert_eq!((group.completed, group.cancelled, group.errored), (1, 2, 0), "the items not started are cancelled, not failed");
    assert_eq!(format!("{:?}", error.kind), "StoppedByPerson", "{error}");
    assert!(!error.to_string().contains("sibling"), "nothing failed: {error}");
}

/// A sibling's failure is still told as one: the arms it stops are
/// cancelled with the words that say a sibling failed, and the run fails
/// with the sibling's own error.
#[tokio::test]
async fn a_siblings_failure_still_says_a_sibling_failed() {
    let ir = ir_of(STEP_SRC);
    let progress = RunProgress::new("r1");
    let rt = runtime(None, Arc::new(Notify::new()), Some(1), Arc::new(AtomicUsize::new(0))).with_run_progress(progress.clone());
    let error = run_agent(&ir, "main", vec![ints(&[1, 2, 3]), Value::Int(1)], &rt).await.expect_err("the first item fails");
    assert!(error.to_string().contains("no step for 1"), "the sibling's own failure is the run's: {error}");
    let group = progress.snapshot().groups[0].clone();
    assert_eq!((group.errored, group.cancelled), (1, 2));
    assert_eq!(
        crate::errors::InterpErrorKind::ParallelArmCancelled.to_string(),
        "parallel arm cancelled after a sibling failed (reversible boundary)"
    );
}
