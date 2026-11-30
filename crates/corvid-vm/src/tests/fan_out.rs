//! Dynamic fan-out tests (B46 FO-2): `parallel for x in list, at most N:`.
//!
//! A tool written in Rust counts the calls running at once and in total,
//! so each test sees what the scheduler did: the order of the results,
//! the limit, the failure rule, the budget refused before any item
//! starts, and a replay that never calls the tool.

use super::*;
use corvid_runtime::tracing::Tracer;
use corvid_runtime::RuntimeError;
use serde_json::json;
use std::sync::atomic::{AtomicUsize, Ordering};

const DOUBLE_SRC: &str = "\
effect slow_call:
    cost: $0.01

tool double(n: Int) -> Int uses slow_call

agent main(items: List<Int>, limit: Int) -> List<Int>:
    return parallel for n in items, at most limit:
        double(n)
";

#[derive(Default)]
struct Counts {
    running: AtomicUsize,
    most: AtomicUsize,
    calls: AtomicUsize,
}

/// A runtime whose `double` sleeps longer for smaller numbers, so items
/// finish in reverse order, and fails for `fail_on`.
fn runtime(counts: Arc<Counts>, fail_on: Option<i64>) -> Runtime {
    Runtime::builder()
        .approver(Arc::new(ProgrammaticApprover::always_yes()))
        .tool("double", move |args| {
            let counts = counts.clone();
            async move {
                let n = args[0].as_i64().unwrap();
                counts.calls.fetch_add(1, Ordering::SeqCst);
                let now = counts.running.fetch_add(1, Ordering::SeqCst) + 1;
                counts.most.fetch_max(now, Ordering::SeqCst);
                tokio::time::sleep(std::time::Duration::from_millis((40 - n.min(39)) as u64)).await;
                counts.running.fetch_sub(1, Ordering::SeqCst);
                if Some(n) == fail_on {
                    return Err(RuntimeError::ToolFailed { tool: "double".into(), message: format!("no double for {n}") });
                }
                Ok(json!(n * 2))
            }
        })
        .build()
}

fn ints(values: &[i64]) -> Value {
    Value::List(crate::value::ListValue::new(values.iter().map(|n| Value::Int(*n))))
}

fn as_ints(value: Value) -> Vec<i64> {
    let Value::List(list) = value else { panic!("expected a List, got {value:?}") };
    list.iter_cloned()
        .into_iter()
        .map(|v| match v {
            Value::Int(n) => n,
            other => panic!("expected Int, got {other:?}"),
        })
        .collect()
}

#[tokio::test]
async fn results_come_in_the_inputs_order_whatever_order_they_finish() {
    let ir = ir_of(DOUBLE_SRC);
    let counts = Arc::new(Counts::default());
    let rt = runtime(counts.clone(), None);
    let out = run_agent(&ir, "main", vec![ints(&[1, 2, 3, 4, 5]), Value::Int(5)], &rt).await.expect("run");
    assert_eq!(as_ints(out), [2, 4, 6, 8, 10]);
    assert_eq!(counts.calls.load(Ordering::SeqCst), 5);
}

#[tokio::test]
async fn no_more_than_the_limit_run_at_once() {
    let ir = ir_of(DOUBLE_SRC);
    let counts = Arc::new(Counts::default());
    let rt = runtime(counts.clone(), None);
    let items: Vec<i64> = (1..=12).collect();
    let out = run_agent(&ir, "main", vec![ints(&items), Value::Int(3)], &rt).await.expect("run");
    assert_eq!(as_ints(out), items.iter().map(|n| n * 2).collect::<Vec<_>>());
    let most = counts.most.load(Ordering::SeqCst);
    assert!(most <= 3, "{most} ran at once with `at most 3`");
    assert!(most >= 2, "the items ran one at a time ({most}); the fan-out did not run them at once");
}

/// A failure fails the fan-out, and with one at a time, no item after it
/// starts.
#[tokio::test]
async fn a_failure_fails_the_fan_out_and_starts_nothing_after_it() {
    let ir = ir_of(DOUBLE_SRC);
    let counts = Arc::new(Counts::default());
    let rt = runtime(counts.clone(), Some(2));
    let err = run_agent(&ir, "main", vec![ints(&[1, 2, 3, 4]), Value::Int(1)], &rt).await.expect_err("item 2 fails");
    assert!(err.to_string().contains("no double for 2"), "{err}");
    assert_eq!(counts.calls.load(Ordering::SeqCst), 2, "items 3 and 4 started after the failure");
}

#[tokio::test]
async fn a_limit_outside_one_to_256_is_refused_when_it_is_a_name() {
    let ir = ir_of(DOUBLE_SRC);
    let counts = Arc::new(Counts::default());
    let rt = runtime(counts.clone(), None);
    let err = run_agent(&ir, "main", vec![ints(&[1]), Value::Int(0)], &rt).await.expect_err("limit 0");
    assert!(matches!(err.kind, InterpErrorKind::FanOutLimit { limit: 0 }), "{err}");
    assert_eq!(counts.calls.load(Ordering::SeqCst), 0);
}

fn budgeted(most: i64) -> String {
    format!(
        "\
effect slow_call:
    cost: $0.01

tool double(n: Int) -> Int uses slow_call

@budget($0.05)
agent main(count: Int where between(1, {most})) -> List<Int>:
    return parallel for n in range(0, count), at most 4:
        double(n)
"
    )
}

fn type_errors(src: &str) -> Vec<String> {
    let (file, _) = parse_file(&lex(src).unwrap());
    let resolved = resolve(&file);
    typecheck(&file, &resolved).errors.iter().map(|e| e.to_string()).collect()
}

/// Under `@budget`, a fan-out's worst case is its most items times one
/// item's worst case, checked before the program runs, as a loop's is.
#[tokio::test]
async fn a_budgeted_fan_out_is_checked_against_its_most_items() {
    let fits = budgeted(5);
    assert!(type_errors(&fits).is_empty(), "{:?}", type_errors(&fits));
    let ir = ir_of(&fits);
    let counts = Arc::new(Counts::default());
    let rt = runtime(counts.clone(), None);
    let out = run_agent(&ir, "main", vec![Value::Int(5)], &rt).await.expect("within budget");
    assert_eq!(as_ints(out), [0, 2, 4, 6, 8]);

    let too_many = type_errors(&budgeted(10));
    assert!(too_many.iter().any(|e| e.contains("budget")), "{too_many:?}");
    // Over a list whose length is not known, the budget cannot be checked,
    // so the program is refused rather than run on hope.
    let unbounded = DOUBLE_SRC.replace("agent main", "@budget($0.05)\nagent main");
    assert!(type_errors(&unbounded).iter().any(|e| e.contains("fan-out")), "{:?}", type_errors(&unbounded));
}

/// A recorded fan-out replays to the same result, each item served its
/// own recorded answer, without calling the tool.
#[tokio::test]
async fn a_recorded_fan_out_replays_without_calling_the_tool() {
    let dir = tempfile::tempdir().expect("tempdir");
    let trace_path = dir.path().join("fan_out.jsonl");
    let ir = ir_of(DOUBLE_SRC);
    let items = [5, 1, 4, 2, 3];
    {
        let counts = Arc::new(Counts::default());
        let rt = Runtime::builder()
            .approver(Arc::new(ProgrammaticApprover::always_yes()))
            .tool("double", {
                let counts = counts.clone();
                move |args| {
                    let counts = counts.clone();
                    async move {
                        counts.calls.fetch_add(1, Ordering::SeqCst);
                        let n = args[0].as_i64().unwrap();
                        tokio::time::sleep(std::time::Duration::from_millis((10 - n) as u64 * 3)).await;
                        Ok(json!(n * 2))
                    }
                }
            })
            .tracer(Tracer::open_path(&trace_path, "r-fan-out"))
            .build();
        let out = run_agent(&ir, "main", vec![ints(&items), Value::Int(5)], &rt).await.expect("recorded run");
        assert_eq!(as_ints(out), [10, 2, 8, 4, 6]);
    }
    let replay_counts = Arc::new(Counts::default());
    let replay = {
        let counts = replay_counts.clone();
        Runtime::builder()
            .approver(Arc::new(ProgrammaticApprover::always_yes()))
            .tool("double", move |_| {
                let counts = counts.clone();
                async move {
                    counts.calls.fetch_add(1, Ordering::SeqCst);
                    Ok(json!(-1))
                }
            })
            .replay_from(&trace_path)
            .build()
    };
    let out = run_agent(&ir, "main", vec![ints(&items), Value::Int(5)], &replay).await.expect("replayed run");
    assert_eq!(as_ints(out), [10, 2, 8, 4, 6]);
    assert_eq!(replay_counts.calls.load(Ordering::SeqCst), 0, "the replay called the tool");
}

/// A traced fan-out reads in lineage as one group with a branch per item,
/// in input order: the item that finished, the one that failed, and the
/// one the failure kept from starting, each with the steps it took. Each
/// item that started records its end and what it spent.
#[tokio::test]
async fn a_traced_fan_out_is_one_group_with_a_branch_per_item() {
    use corvid_runtime::{LineageKind, LineageStatus};
    let dir = tempfile::tempdir().expect("tempdir");
    let trace_path = dir.path().join("fan_out.jsonl");
    let ir = ir_of(DOUBLE_SRC);
    {
        let counts = Arc::new(Counts::default());
        let rt = Runtime::builder()
            .approver(Arc::new(ProgrammaticApprover::always_yes()))
            .tool("double", move |args| {
                let counts = counts.clone();
                async move {
                    counts.calls.fetch_add(1, Ordering::SeqCst);
                    let n = args[0].as_i64().unwrap();
                    if n == 2 {
                        return Err(RuntimeError::ToolFailed { tool: "double".into(), message: "no double for 2".into() });
                    }
                    Ok(json!(n * 2))
                }
            })
            .tracer(Tracer::open_path(&trace_path, "r-fan-out-lineage"))
            .build();
        run_agent(&ir, "main", vec![ints(&[1, 2, 3]), Value::Int(1)], &rt).await.expect_err("item 2 fails");
    }
    let events = corvid_trace_schema::read_events_from_path(&trace_path).expect("trace");
    let finished_costs: Vec<f64> = events
        .iter()
        .filter_map(|event| match event {
            corvid_trace_schema::TraceEvent::HostEvent { name, payload, .. } if name == corvid_runtime::PARALLEL_BRANCH_FINISHED => {
                payload.get("cost").and_then(|c| c.as_f64())
            }
            _ => None,
        })
        .collect();
    assert_eq!(finished_costs.len(), 2, "the two items that started each recorded their end");
    // What an item spent is what it was charged: model spend. A tool's
    // declared cost is its worst case for `@budget`, checked before the run,
    // so these items, which call no model, spent nothing.
    assert_eq!(finished_costs, [0.0, 0.0]);

    let lineage = corvid_runtime::lineage_from_trace(&events);
    let parent_name = |span: &corvid_runtime::LineageEvent| {
        lineage.iter().find(|p| p.span_id == span.parent_span_id).map(|p| p.name.clone()).unwrap_or_default()
    };
    let group = lineage.iter().find(|s| s.kind == LineageKind::Parallel).expect("a parallel span");
    assert_eq!((group.name.as_str(), group.status), ("parallel for n", LineageStatus::Failed));
    let branches: Vec<_> = lineage
        .iter()
        .filter(|s| s.kind == LineageKind::ParallelBranch)
        .map(|s| (s.name.as_str(), s.status, parent_name(s)))
        .collect();
    assert_eq!(
        branches,
        vec![
            ("n[0]", LineageStatus::Ok, "parallel for n".to_string()),
            ("n[1]", LineageStatus::Failed, "parallel for n".to_string()),
            ("n[2]", LineageStatus::Cancelled, "parallel for n".to_string()),
        ]
    );
    let calls: Vec<_> = lineage.iter().filter(|s| s.name == "double").map(|s| (s.status, parent_name(s))).collect();
    assert_eq!(calls, vec![(LineageStatus::Ok, "n[0]".to_string()), (LineageStatus::Failed, "n[1]".to_string())]);
}
