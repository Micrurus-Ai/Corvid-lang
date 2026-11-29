//! Native model inference N5c: a GGUF model's forward pass run by
//! llama.cpp, with Corvid's tokenizer, template, sampling and constraint.
//! The model has random weights, written in the test.
#![cfg(feature = "llama-cpp")]

use corvid_models::testing::TinyGguf;
use corvid_models::{GenerationSettings, GgufEngine, GgufFile, OutputConstraint};
use serde_json::{json, Value};

fn open(engine: GgufEngine) -> (tempfile::TempDir, GgufFile) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tiny.gguf");
    std::fs::write(&path, TinyGguf { context_length: 512, ..TinyGguf::default() }.write()).unwrap();
    let model = GgufFile::open(&path, "models/tiny.gguf").unwrap();
    let model = match engine {
        GgufEngine::Candle => model,
        GgufEngine::LlamaCpp => model.on_llama_cpp().unwrap(),
    };
    (dir, model)
}

const GREEDY: GenerationSettings = GenerationSettings { temperature: None, top_p: None, max_tokens: Some(12), seed: 0 };

#[test]
fn llama_cpp_answers_with_corvids_tokens_and_repeats() {
    let (_dir, model) = open(GgufEngine::LlamaCpp);
    assert_eq!(model.engine(), GgufEngine::LlamaCpp);
    assert_eq!(model.backend_label().as_deref(), Some("llama-cpp"));
    let first = model.generate("Say hello", GREEDY).unwrap_or_else(|e| panic!("{e}"));
    assert!(first.answer_tokens > 0 && first.answer_tokens <= 12, "{first:?}");
    assert_eq!(first.prompt_tokens, model.generate("Say hello", GREEDY).unwrap().prompt_tokens, "Corvid's tokenizer counts the prompt");
    assert_eq!(model.generate("Say hello", GREEDY).unwrap().text, first.text, "greedy answers repeat");
}

#[test]
fn both_engines_see_the_same_logits() {
    // Greedy decoding picks the most likely token, so two engines that
    // compute the same forward pass give the same answer; rounding can
    // differ only where two tokens tie, which random weights rarely do.
    let (_a, candle) = open(GgufEngine::Candle);
    let (_b, llama) = open(GgufEngine::LlamaCpp);
    let a = candle.generate("Say hello", GREEDY).unwrap();
    let b = llama.generate("Say hello", GREEDY).unwrap();
    assert_eq!(a.prompt_tokens, b.prompt_tokens);
    assert_eq!(a.text, b.text, "candle and llama.cpp disagree on a greedy answer");
}

#[test]
fn a_constrained_answer_on_llama_cpp_is_a_value_of_the_type() {
    let (_dir, model) = open(GgufEngine::LlamaCpp);
    let schema = json!({"type": "object", "properties": {"stars": {"type": "integer"}, "liked": {"type": "boolean"}},
        "required": ["stars", "liked"], "additionalProperties": false});
    let constraint = OutputConstraint::new(&schema).unwrap();
    for seed in 0..3 {
        let settings = GenerationSettings { temperature: Some(1.0), top_p: None, max_tokens: None, seed };
        let answer = model.generate_value("Judge", settings, &constraint).unwrap_or_else(|e| panic!("{e}"));
        let value: Value = serde_json::from_str(&answer.text).unwrap();
        assert!(value["stars"].is_i64() && value["liked"].is_boolean(), "{value}");
    }
}
