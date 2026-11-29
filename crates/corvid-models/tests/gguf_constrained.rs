//! Generation constrained to declared types, G2: a GGUF model held to a
//! declared type's schema answers only values of the type. The model has
//! random weights, written in the test, so nothing but the constraint
//! makes its answers valid: every answer, over many weights and sampling
//! seeds, parses and fits the type.
#![cfg(feature = "gguf")]

use corvid_models::testing::TinyGguf;
use corvid_models::{GenerationSettings, GgufFile, ModelError, OutputConstraint};
use serde_json::{json, Value};

fn open(gguf: &TinyGguf) -> (tempfile::TempDir, GgufFile) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tiny.gguf");
    std::fs::write(&path, gguf.write()).unwrap();
    let model = GgufFile::open(&path, "models/tiny.gguf").expect("the tiny model opens");
    (dir, model)
}

/// A record of an `Int`, a `Bool` and a sum type of unit variants, as
/// `corvid_public_json` writes them.
fn review_schema() -> Value {
    let variant = |name: &str| {
        json!({"type": "object",
            "properties": {"tag": {"const": "variant"}, "type": {"const": "Tone"}, "variant": {"const": name}},
            "required": ["variant"], "additionalProperties": false})
    };
    json!({"type": "object",
        "properties": {"stars": {"type": "integer"}, "liked": {"type": "boolean"},
            "tone": {"oneOf": [variant("Warm"), variant("Harsh")]}, "flags": {"type": "array", "items": {"type": "boolean"}}},
        "required": ["stars", "liked", "tone", "flags"], "additionalProperties": false})
}

#[test]
fn every_answer_is_a_value_of_the_type_whatever_the_weights() {
    let constraint = OutputConstraint::new(&review_schema()).unwrap();
    let mut answers = Vec::new();
    for weights_seed in 1..=4 {
        let (_dir, model) = open(&TinyGguf { weights_seed, context_length: 512, ..TinyGguf::default() });
        for (temperature, seed) in [(None, 0), (Some(1.0), 1), (Some(1.0), 2)] {
            let settings = GenerationSettings { temperature, top_p: None, max_tokens: None, seed };
            let answer = model.generate_value("Judge: hello", settings, &constraint).unwrap_or_else(|e| panic!("{e}"));
            let value: Value = serde_json::from_str(&answer.text).unwrap_or_else(|e| panic!("{:?}: {e}", answer.text));
            assert!(constraint.accepts(&answer.text), "{}", answer.text);
            assert!(value["stars"].is_i64() && value["liked"].is_boolean() && value["flags"].is_array(), "{value}");
            assert!(["Warm", "Harsh"].contains(&value["tone"]["variant"].as_str().unwrap_or("")), "{value}");
            answers.push(answer.text);
        }
    }
    answers.sort();
    answers.dedup();
    assert!(answers.len() > 1, "the values come from the model, not a fixed answer: {answers:?}");
}

#[test]
fn greedy_constrained_answers_repeat() {
    let constraint = OutputConstraint::new(&json!({"type": "array", "items": {"type": "integer"}})).unwrap();
    let (_dir, model) = open(&TinyGguf { context_length: 512, ..TinyGguf::default() });
    let greedy = GenerationSettings { temperature: None, top_p: None, max_tokens: None, seed: 0 };
    let first = model.generate_value("Numbers:", greedy, &constraint).unwrap();
    assert_eq!(first, model.generate_value("Numbers:", greedy, &constraint).unwrap());
}

#[test]
fn a_value_that_cannot_finish_is_refused_never_cut_short() {
    let constraint = OutputConstraint::new(&review_schema()).unwrap();
    let (_dir, model) = open(&TinyGguf { context_length: 512, ..TinyGguf::default() });
    let short = GenerationSettings { temperature: None, top_p: None, max_tokens: Some(3), seed: 0 };
    match model.generate_value("Judge: hello", short, &constraint) {
        Err(ModelError::RunFailed { reason, .. }) => assert!(reason.contains("did not finish"), "{reason}"),
        other => panic!("expected the cut-short value to be refused, got {other:?}"),
    }
}
