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

const TRIAGE: &str = "
type Triage:
    ticket: String
    priority: Uncertain<String>
";

/// A record field declared `Uncertain<T>` is written as
/// `{\"value\", \"confidence\"}` (CV-6a): the answer and how sure the model
/// was, in one value. A field declared plain is written as before.
#[tokio::test]
async fn an_uncertain_field_is_written_with_its_confidence() {
    let (value, _) = run(&format!("{TRIAGE}
agent run(input: String) -> String:
    return Triage(input, classify(input)).to_json()
"))
    .await;
    let text = match value.ungrounded().into_owned() {
        Value::String(text) => text.to_string(),
        other => panic!("expected text, got {other:?}"),
    };
    let json: serde_json::Value = serde_json::from_str(&text).expect("json");
    assert_eq!(json, json!({"ticket": "ticket", "priority": {"value": "refund", "confidence": 0.7}}));

    // A sure value in the same field says so.
    let (value, _) = run(&format!("{TRIAGE}
agent run(input: String) -> String:
    return Triage(input, \"fixed\").to_json()
"))
    .await;
    let text = match value.ungrounded().into_owned() {
        Value::String(text) => text.to_string(),
        other => panic!("expected text, got {other:?}"),
    };
    let json: serde_json::Value = serde_json::from_str(&text).expect("json");
    assert_eq!(json["priority"], json!({"value": "fixed", "confidence": 1.0}));
}

/// The form is read back to the value at that confidence, and a bare
/// value where the form is expected is refused with the shape it needs.
#[tokio::test]
async fn an_uncertain_field_is_read_from_its_form() {
    let (value, _) = run(&format!("{TRIAGE}
agent run(input: String) -> Float:
    parsed = Triage.from_json(\"{{\\\"ticket\\\":\\\"t\\\",\\\"priority\\\":{{\\\"value\\\":\\\"refund\\\",\\\"confidence\\\":0.4}}}}\")
    return match parsed:
        Ok(triage) -> triage.priority.confidence()
        Err(problem) -> 2.0
"))
    .await;
    assert_confidence(value, 0.4);

    let (value, _) = run(&format!("{TRIAGE}
agent run(input: String) -> String:
    parsed = Triage.from_json(\"{{\\\"ticket\\\":\\\"t\\\",\\\"priority\\\":\\\"refund\\\"}}\")
    return match parsed:
        Ok(triage) -> \"read\"
        Err(problem) -> problem.message
"))
    .await;
    let message = match value {
        Value::String(text) => text.to_string(),
        other => panic!("expected the decode failure's message, got {other:?}"),
    };
    assert!(message.contains("priority") && message.contains("`value` and `confidence`"), "{message}");
}

/// An action declared `-> Uncertain<T>` keeps the wrapper on its result
/// type, so what it answers a caller is the value and its confidence
/// (CV-6b). The same body under a plain `agent` is read as its `T`.
#[tokio::test]
async fn an_actions_result_is_written_with_its_confidence() {
    let source = format!("{DECLS}
action run(input: String) -> Uncertain<String> requires anyone:
    return classify(input)

agent plain(input: String) -> Uncertain<String>:
    return classify(input)
");
    let ir = ir_of(&source);
    let rt = runtime(Arc::new(AtomicUsize::new(0)));
    let types: std::collections::HashMap<_, _> = ir.types.iter().map(|ty| (ty.id, ty)).collect();
    let written = |name: &'static str, value: Value| {
        let agent = ir.agents.iter().find(|agent| agent.name == name).expect("declared");
        crate::public_json::encode_public_json(&value, &agent.return_ty, &types).expect("a JSON form")
    };

    let value = run_agent(&ir, "run", vec![Value::String(Arc::from("ticket"))], &rt).await.expect("run");
    assert_eq!(written("run", value), json!({"value": "refund", "confidence": 0.7}));

    let value = run_agent(&ir, "plain", vec![Value::String(Arc::from("ticket"))], &rt).await.expect("run");
    assert_eq!(written("plain", value), json!("refund"));
}

/// An action's input declared `Uncertain<T>` keeps the wrapper on its
/// parameter type, so a caller sends the value with its confidence and
/// the body reads it (CV-6b). A bare value is refused with the shape.
#[tokio::test]
async fn an_actions_input_is_read_with_its_confidence() {
    let source = format!("{DECLS}
action run(guess: Uncertain<String>) -> Float requires anyone:
    return guess.confidence()
");
    let ir = ir_of(&source);
    let rt = runtime(Arc::new(AtomicUsize::new(0)));
    let types: std::collections::HashMap<_, _> = ir.types.iter().map(|ty| (ty.id, ty)).collect();
    let agent = ir.agents.iter().find(|agent| agent.name == "run").expect("declared");
    let ty = &agent.params[0].ty;

    let sent = json!({"value": "refund", "confidence": 0.4});
    let guess = crate::public_json::decode_public_json(&sent, ty, &types, crate::public_json::UnknownFields::Reject).expect("the pair is its form");
    let value = run_agent(&ir, "run", vec![guess], &rt).await.expect("run");
    assert_confidence(value, 0.4);

    let bare = crate::public_json::decode_public_json(&json!("refund"), ty, &types, crate::public_json::UnknownFields::Reject);
    assert!(bare.is_err(), "a bare value is not an uncertain value's form");
}
