//! A model's answer carries its confidence where its type says
//! `Uncertain<T>` (confidence on values CV-3): a program reads it with
//! `value.confidence()`, a built-in method's result keeps it, and a
//! confidence gate reads it on a value computed from the answer.

use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

const DECLS: &str = r#"
effect unsure:
    confidence: 0.70

effect gated_action:
    trust: autonomous_if_confident(0.90)

type Verdict:
    label: String
    score: Int

prompt classify(input: String) -> String uses unsure:
    "Classify {input}."

prompt review(change: String) -> Verdict uses unsure:
    "Review {change}."

tool act(label: String) -> String uses gated_action
"#;

fn runtime(approvals: Arc<AtomicUsize>) -> Runtime {
    Runtime::builder()
        .llm(Arc::new(
            MockAdapter::new("mock")
                .reply("classify", json!("refund"))
                .reply("review", json!({"label": "risky", "score": 4})),
        ))
        .default_model("mock")
        .tool("act", |args| async move { Ok(json!(format!("acted:{}", args[0].as_str().unwrap()))) })
        .approver(Arc::new(ProgrammaticApprover::new(move |_| {
            approvals.fetch_add(1, Ordering::SeqCst);
            ApprovalDecision::Approve
        })))
        .build()
}

async fn run(body: &str) -> (Value, usize) {
    let ir = ir_of(&format!("{DECLS}{body}"));
    let approvals = Arc::new(AtomicUsize::new(0));
    let rt = runtime(Arc::clone(&approvals));
    let value = run_agent(&ir, "run", vec![Value::String(Arc::from("ticket"))], &rt).await.expect("run");
    (value, approvals.load(Ordering::SeqCst))
}

#[track_caller]
fn assert_confidence(value: Value, expected: f64) {
    match value {
        Value::Float(found) => assert!((found - expected).abs() < 1e-9, "confidence {found}, expected {expected}"),
        other => panic!("expected a Float, got {other:?}"),
    }
}

#[tokio::test]
async fn a_program_reads_an_answers_confidence() {
    let (value, _) = run("
agent run(input: String) -> Float:
    label = classify(input)
    return label.confidence()
")
    .await;
    assert_confidence(value, 0.70);
}

/// A built-in method, an operator, a field read and an index each give a
/// value as unsure as what went in. A method call once dropped it.
#[tokio::test]
async fn what_is_computed_from_an_answer_keeps_its_confidence() {
    let (value, _) = run("
agent run(input: String) -> Float:
    loud = classify(input).to_upper()
    return loud.confidence()
")
    .await;
    assert_confidence(value, 0.70);

    let (value, _) = run("
agent run(input: String) -> Float:
    verdict = review(input)
    words = (\"label: \" + verdict.label).split(\" \")
    return words[1].confidence()
")
    .await;
    assert_confidence(value, 0.70);

    let (value, _) = run("
agent run(input: String) -> Float:
    high = review(input).score > 3
    return high.confidence()
")
    .await;
    assert_confidence(value, 0.70);
}

/// The gate asks a person about a value computed from an unsure answer by
/// a method call, as it does about the answer itself.
#[tokio::test]
async fn the_gate_reads_the_confidence_of_a_methods_result() {
    let (value, approvals) = run("
@trust(autonomous)
agent run(input: String) -> String:
    return act(classify(input).to_upper())
")
    .await;
    assert_eq!(value, Value::String(Arc::from("acted:REFUND")));
    assert_eq!(approvals, 1, "the method's result is as unsure as the answer");
}

/// The triage program of the design: a program branches on how sure the
/// model was, and a sure-enough value still meets the gate.
#[tokio::test]
async fn a_program_branches_on_confidence() {
    let (value, approvals) = run("
@trust(autonomous)
agent run(input: String) -> String:
    label = classify(input)
    if label.confidence() < 0.8:
        return \"needs a person\"
    return act(label)
")
    .await;
    assert_eq!(value, Value::String(Arc::from("needs a person")));
    assert_eq!(approvals, 0);
}

/// An unsure answer is still its value: it compares, encodes and returns
/// as the type it was declared.
#[tokio::test]
async fn an_unsure_answer_is_still_its_value() {
    let (value, _) = run("
agent run(input: String) -> String:
    verdict = review(input)
    if verdict.label == \"risky\":
        return verdict.to_json()
    return \"no\"
")
    .await;
    assert_eq!(value.ungrounded().into_owned(), Value::String(Arc::from("{\"label\":\"risky\",\"score\":4}")));
}

/// A helper that declares `Uncertain<T>` reads the confidence of what it
/// is given: the answer's, or 1.0 for a plain value (CV-3b).
#[tokio::test]
async fn a_helper_reads_the_confidence_of_its_parameter() {
    let helper = "
fn how_sure(label: Uncertain<String>) -> Float:
    return label.confidence()
";
    let (value, _) = run(&format!("{helper}
agent run(input: String) -> Float:
    return how_sure(classify(input))
"))
    .await;
    assert_confidence(value, 0.70);

    let (value, _) = run(&format!("{helper}
agent run(input: String) -> Float:
    return how_sure(input)
"))
    .await;
    assert_confidence(value, 1.0);
}

/// A confidence ends where the type says (CV-3c). Passed to a parameter
/// declared `Uncertain<T>` the answer keeps it, and the gate in the helper
/// asks a person. Dropped on purpose before a plain parameter, it is gone:
/// the helper's value is a sure one and the gate does not ask. Before, the
/// interpreter carried it through the plain parameter, which the type did
/// not say and a compiled binary could not do.
#[tokio::test]
async fn a_confidence_ends_where_the_type_says() {
    let (value, approvals) = run("
@trust(autonomous)
agent relay(label: Uncertain<String>) -> String:
    return act(label)

@trust(autonomous)
agent run(input: String) -> String:
    return relay(classify(input))
")
    .await;
    assert_eq!(value, Value::String(Arc::from("acted:refund")));
    assert_eq!(approvals, 1, "kept across the call, the gate reads it");

    let (value, approvals) = run("
@trust(autonomous)
agent relay(label: String) -> String:
    return act(label)

@trust(autonomous)
agent run(input: String) -> String:
    return relay(classify(input).ignoring_confidence())
")
    .await;
    assert_eq!(value, Value::String(Arc::from("acted:refund")));
    assert_eq!(approvals, 0, "dropped on purpose, the value is a sure one");
}
